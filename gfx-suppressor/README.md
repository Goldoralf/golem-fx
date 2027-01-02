# gfx-suppressor

> **Status: CODED v0.1.0, 2026-12-25** (Claude Opus 5.5), from the reviewed design below (design Claude Opus 5.5,
> review Claude Fable 5.2, the Review at the end, whose decisions are applied). Displayed **"GoleM FX
> Anti-Feedback"** (face "Anti-Fb", catalogue short "AntiFb"); crate `gfx-suppressor`, new golem block
> **`feedback-suppressor`** (category `eq`), VST3 class id `GoleMFxAntiFb001`. Zero latency. Measured on the Rust
> code with gfx-bench's closed-loop harness (details in **As coded**):
> - **v1 ships as the ring-out** (Learn + the Fixed bank) on any lane, and **Speech** Live for spoken word.
>   **Music Live failed the voice gate** after the stop rule's body trial and candidate A (rows 1b and 3b), so
>   `live_count` defaults to 0 and every Music preset stores 0 (Raph's fallback). B (dither lock-in) was not built.
> - Row 2, Learn: within 1 dB of the oracle in 6 of 7 rooms (modal room: ASG 0 against 2.8). Speech: 4 of 7.
> - Rows 0 / 1 on synthetic voice (20 min, `sens` 50 and 70): 1.5 trials / min, 0 confirmed. Pending Raph's takes.
> - gfx-bench `check` 32 / 32 at 44.1 – 192 kHz, latency 0 measured = 0 reported; CPU ≈ 0.8 µs / sample mono at
>   48 kHz on a loaded machine (two STFT grids always on while playing; next to nothing bypassed); presets −1.8 … 0 dB re bypass.
>
> The design's original status follows.
>
> A numpy prototype settled four design questions (§1.6, figures marked [P]). It runs a closed loop: a
> synthetic room, a forward gain, a soft-clipping PA, and the detector with its notches in the loop at
> 16 kHz. Its results are honest and mixed:
> - **Without confirmation** (a notch set as soon as something is detected, the published scheme), straight
>   tones get notched. In 12 s, the prototype set 4 notches on a straight-sung vowel, 8 on near-pure tones
>   and 8 on golem's clean guitar DI. It added 4 – 6 dB of stable gain.
> - **With a trial notch** (a −6 dB notch that confirms itself only if the peak then falls), confirmed notches
>   on voice and near-pure tones went to 0 – 1. The guitar DI still got 7 in 12 s, and added stable gain fell
>   to 1 – 3 dB. In a flat room at +3 dB over the MSG, the feedback was heard up to −32 dBFS before
>   it was caught.
>
> So telling a held note from feedback is **not solved**. It is the gate of §3.8: the Rust bench must pass it
> on golem's DIs before the rest of the pedal is coded.
>
> **The review's verdict**: the ring-out (Learn, the Fixed bank) and Speech are sound and worth building now.
> Music Live is at risk: re-run, the prototype starts 3 trials per second on the guitar DI and confirms one
> in five. v1 is a **voice** block; guitar lanes get the ring-out only until §3.8 passes on acoustic takes.

golem's **automatic feedback (larsen) suppressor**: a live utility for a vocal mic or an acoustic guitar that
feeds a PA or wedges in the same room. Raph is building a dedicated rehearsal golem in a flight case, and in a
rehearsal room the singer's mic and the acoustic guitar's mic or pickup ring and howl. The pedal finds a
growing, persistent, narrow spectral peak. It places a narrow notch on it in the time domain, so the audio
path has **zero latency**. Two kinds of notch:
- **Fixed** notches, learned during a ring-out. Golem saves them per room.
- **Live** notches, which catch new feedback during the set and age out.

Who uses it: singers and acoustic players in a rehearsal room or a small venue, where nobody stands at a desk
to pull a fader. The sound when it works: nothing. The voice stays as it was, and the howl is gone before
anyone flinches. What it is not:
- not a feedback-sustain pedal (gfx-sustainer, the opposite effect);
- not a manual EQ (gfx-eq, gfx-geq), though its Fixed bank works as a six-notch manual EQ;
- not a resonance tamer for mixing (gfx-spectralcomp, gfx-deesser's de-harsh).

Mono 1 / 1 first, 2 / 2 second (linked detection, the same notches on both channels).

## 1. State of the art

Survey of 2026-12-25. **[V]** read in a primary source (manual, paper, maker page) · **[F]** review, forum,
search summary · **[P]** measured on this design's prototype · **[A]** computed here (colour
distances, contrast) · **[I]** inference · **[U]** claimed, not
verified. Brand names below are sound references only. None appears in the pedal's name, parameters or preset
names.

### 1.1 Literature

The reference is van Waterschoot & Moonen, *Fifty years of acoustic feedback control: state of the art and
future challenges*, Proc. IEEE 99(2), 2011 (KU Leuven TR 08-13, read in full) [V]. It has three families.

**Phase modulation (PFC): frequency shifting.** Schroeder (1964) shifts the whole signal by about 5 Hz.
That is half the mean spacing of room-response peaks (~10 Hz), so the loop gain averages out instead of
peaking.
- An MSG increase of up to 14 dB was reported, but the subjectively acceptable increase is about 6 dB before
  beating is heard.
- Schroeder claims a 5 Hz shift is inaudible on speech and music. Svensson's perceptual study finds FS suited
  to transient signals like speech, and "less appropriate for sustained tones" in music.
- It "does not preserve the harmonic relations" of voiced speech and music.

What we take: an optional `shift` for spoken word only (§2.6). It stays off for music: 5 Hz is a semitone at
82 Hz [I, arithmetic: 1200·log2(87/82) ≈ 102 ¢].

**Gain reduction: notch-filter-based howling suppression (NHS).** NHS works in two stages: howling detection,
then notch design. van Waterschoot defines the published detection features (§V-B1, eqs. 41 – 51):

| Feature | What it measures | Published thresholds |
|---|---|---|
| PTPR | Peak level re an absolute threshold | P0 ≈ 85 dB SPL at 1 m |
| PAPR | Peak power re the frame's mean power | 6 dB, 10 dB, 10·log10(M/150)²; Kawamura: adaptive. The evaluation uses **33 dB for speech and 55 dB for music**: "tonal components in an audio signal are much more easily misclassified" |
| PHPR | Peak re its (sub)harmonics at m ∈ {0.5, 1.5, 2, 3, 4} | 30 – 33 dB |
| PNPR | Peak re neighbouring bins | "Peakness": 15 dB over six neighbours each side, averaged over 8 frames |
| IPMP | In how many of the last Q_M frames the peak was a candidate | 3 of 3, or ≥ 3 of 5 |
| IMSD | Deviation of the dB slope over Q_M frames (howling grows linearly in dB) | |IMSD| ≤ 0.05, Q_M = 7 |

Notch design, as published:
- Second-order IIR sections in cascade.
- A first notch at **−3 dB** [32, 34] or **−6 dB** [44, 45], deepened by the same step if the howl persists.
- Constant-Q width "typically 1/10 – 1/60 octave".
- The centre frequency interpolated from the neighbouring bins (eq. 54).
- Fixed notches set at initialisation on the room's eigenfrequencies. Variable notches catch moving howls.
- Ringing artefacts when a notch switches in, avoided by gradual activation (a leaky integrator).
- "Hardly any research" on when to deactivate a notch. Terada & Murase deactivate after a time inversely
  proportional to the interval between occurrences.

**NHS limits** (the same paper):
- At most **~10 dB** of MSG increase, Schroeder's statistical bound, when every loop-gain peak is removed.
  In practice much less.
- Manual notching gives 5 – 8 dB.
- At +10 dB over the MSG, "over 20 frequencies" are unstable, most of them at 100 – 1,500 Hz. Notching them
  all is a broadband cut.
- The paper's comparison (§VII) runs three detectors (PHPR + IPMP; PAPR; PNPR + IMSD "FEP") on speech and on
  music. On music the first two "result in an extremely poor sound quality", from false detections. Only the
  PNPR + IMSD scheme is "suited for audio applications".

**Adaptive feedback cancellation (AFC).** AFC models the loudspeaker-to-mic path and subtracts the predicted
feedback. It gives the most MSG (up to 14 dB in real time, with 2,048-tap frequency-domain filters) and the
best quality with prewhitening (PEM-AFROW). But:
- it needs the **loudspeaker signal** as a reference;
- it suffers correlation bias on tonal music;
- its cost multiplies with every speaker / mic pair.

**Out of scope in v1 [I].** The reference AFC needs, for the loop that passes through this mic, is this
lane's own share of the PA feed, and the pedal's output is that signal before the lane's later blocks and the
master. So the reference is at hand without a key bus (a compressor after the pedal makes the path
time-varying, no more). What keeps AFC out of v1 is its bias on tonal music and its cost, not golem's
routing. What the pedal does get for free is the mic's response to its own notch: that is the trial of §2.4.

### 1.2 Hardware and software

| Reference | How it works | What users report | What we take |
|---|---|---|---|
| **dbx AFS2** (2-ch rack) [V, owner's manual] | 24 filters per channel, **Fixed / Live** split set by `FIXED FILTERS` 0 – 24 (default 12). Widths down to **1/80 octave**, three content modes: Speech (fastest), Speech / Music, Music (narrowest, "sonic quality"). Every filter "allowed to widen" on wider regions. Fixed filters "cannot differentiate between what is music and what is feedback": they are for the ring-out only, may move and widen while ringing out, and are frozen when Live mode starts. They survive power cycles, stored in presets. Live filters "detect feedback within complex program material", with fewer false sets on "feedback-like music material, such as flute". **Live Lift**: after `LIFT AFTER` (5 s – 60 min) a Live filter is released by **3 dB steps**; if feedback returns it is set again and the timer restarts. When all are used, **round robin** (oldest first). `SENSITIVITY` ±6 dB moves both the level and the music / feedback line. `VIRTUAL HIGHPASS` 30 – 500 Hz: no filter below it. A Wizard rings out, then switches to Live | Sound On Sound reviewed it [F, not read]. The manual itself admits Fixed mode notches any sustained sound | The whole architecture: Fixed + Live, lift by 3 dB steps with re-set, round robin, ±6 dB sensitivity, content modes, a lowest frequency. **Our Fixed bank is parameters** golem can save per room |
| **Behringer FBQ1000 / FBQ2496** [V, maker page; F, manual excerpts] | 12 automatic filters per channel (24 in all, 2 ch). Modes: Parametric, **Single-Shot** (detect, then lock: "feedback of constant frequency, e.g. fixed-position microphones"), **Auto** (continuous, resets filters). The width and depth keep adapting after a filter locks. Detection sensitivity −6 dB standard, −9 dB for pure speech | Cheap, widely used; "ultra-fast" detection claimed [U] | Single-Shot = our ring-out; adaptive width after lock |
| **Sabine FBX** (FBX-1200 / 2400 / 2410, SOLO) [V, spec sheets] | Dynamic vs fixed filters, user-selectable split. Constant-Q width **1/10 or 1/5 octave**. Sabine: "filters narrower than 1/10 of an octave allow the feedback to return with very little provocation". Patented (US 5,245,665) | The pioneer (1990s) [F] | The opposite argument to dbx's 1/80: narrow notches let the howl slip to the skirt (§2.4, notch hopping). We default to 1/20 octave, widen on return, and cap at 1/5 |
| **Shure DFR22 / DFR11EQ** [V, brochure, software guide] | Filters **1/10 – 1/70 octave, depth up to 18 dB** (0.5 dB steps). DFR11EQ: 10 notches, 5 fixed + 5 dynamic by default, split adjustable. "High Q" mode: Q rises as the notch deepens (narrower when deeper); "Low Q" keeps the shape. **Auto Clear** removes dynamic filters after a set time | Discontinued | Depth cap 18 dB as the default; the deeper-is-narrower law (§2.4) |
| **Yamaha DME / digital-mixer FBS** [V, DME manual: a Speech / Music mode, a Suppression Level, Bypass] | Feedback suppressor components; detect peaks before use and monitor during use | — | Speech / Music as the main behaviour switch |
| **Allen & Heath (Qu, SQ)** [F, A&H forum] | No built-in automatic feedback suppressor; users ask for one; pros ring out with PEQ / GEQ on the outputs | "'feedback eliminator' is not something I see being used in pro settings very often" [F] | Pros distrust live notching. **Fixed (ring-out) matters more than Live**: a reason for golem to store the Fixed bank per room |
| **Waves X-FDBK** (plugin) [V/F, user guide and maker page] | **Up to 20 narrow, automatically tuned filters**, bandwidth and cut auto-optimised. `SETUP` runs the detection engine; `ADD` adds one filter at a time. The guide says it does not recommend SETUP during a live show, and that it is "not the silver bullet". Latency unpublished [U] | Used as a ring-out tool | A ring-out gesture (`learn`), notches that stay; live detection treated as the risky part it is |
| **Alpha Labs De-Feedback** (plugin, 2025 – 26) [F, reviews] | Not notches: a model separates voice from "room noise and feedback" and cancels the non-voice part; "doesn't change your frequency response". 4.9 ms round-trip at 48 kHz / 16 samples, about 33 % CPU per instance (reviewer). Runs on Fourier transform.engine | Impressive on speech; heavy | Out of reach and out of budget (ML, voice only, ~5 ms, a third of a core). Noted as the current frontier |
| **Fishman Aura Spectrum DI** (acoustic pedal) [F, Sound On Sound] | **Three automatic tracking notches** and a **phase (polarity) switch**. The first notch locks as the gain rises, then the next ones. SOS: works "without significantly compromising the tone", but "feedback can get pretty loud before it triggers the filters": ring out at the soundcheck | Discontinued | Few notches suffice on an acoustic guitar. `polarity` (§2.7). The SOS warning is our reaction-time problem |
| **Boss AD-10** (acoustic preamp) [F, manual summaries, Boss page] | Anti-Feedback: **two notches** (NOTCH1 / NOTCH2), manual or **automatic scan**, a footswitch that triggers the scan. Thomann: notches on "the fundamental and its first overtone" [U] | — | A footswitch learn (`learn`) |
| iZotope Dialogue Isolate, Klark Teknik [U] | No zero-latency live feedback product found; dialogue isolation is offline or latent | — | — |

### 1.3 What players and engineers say [F]

- Ring-out first, live protection second: AFS2 Wizard, X-FDBK guide, SOS on the Fishman, the A&H forum.
- The classic false positive is a **sustained pure-ish tone**: flute (dbx), whistled or straight-sung notes,
  a sustained high guitar note. A Live system that notches the singer's held note is worse than none.
- Notches that are too narrow let the howl come back next to them (Sabine). Too many notches thin the sound
  (van Waterschoot, the A&H forum).
- "Feedback can get pretty loud before it triggers the filters" (SOS, Fishman): reaction time is heard.

### 1.4 What golem plays today

Nothing. `~/golem/library/catalog/effects.json` (checked 2026-12-25) has no feedback, larsen or howl block.
golem's `deesser` and `eq` are the nearest blocks. A new block type is needed.

### 1.5 What we conclude

1. **Zero latency is natural here.** Detection runs on an analysis path (an STFT on a decimated copy). The
   notches are time-domain IIR sections on the audio path (gfx-dsp `svf` Bell). Reported latency 0.
2. **Fixed + Live, as the dbx / Shure / Sabine class**, with the Fixed bank as **parameters**. A ring-out is
   kept per room by golem and recalled with the patch. Live notches age out by 3 dB release steps with
   re-set (AFS2).
3. **Detection** combines published features (PNPR, IPMP, IMSD-style constant dB growth, PHPR / harmonicity)
   with two additions:
   - a reference that is the **local spectral floor**, not the frame's mean (§1.6, decided by the prototype);
   - a **trial notch** that confirms itself by the loop's response.
4. **Music needs a different policy from speech**, as every maker and the literature say (T_PAPR 33 vs
   55 dB, dbx content modes, Yamaha Speech / Music). `content` picks it.
5. **Expected gain: 2 – 6 dB, honestly.** NHS cannot beat ~10 dB (Schroeder's bound). Manual notching gives
   5 – 8 dB. A rehearsal room with a coloured wedge and mic gains most from the first two to four notches.
   - A perfect detector on the prototype's rooms (the review's oracle: ideal notches placed greedily on the
     loop response, [P]) gets **1.6 – 1.7 dB** from six 60 ¢ notches in the flat room and **4.1 – 4.8 dB** in
     the coloured one. Twelve notches of 120 ¢ get 2.9 – 3.4 and 6.8 – 7.7 dB.
   - So: 2 – 5 dB from six narrow notches, up to 8 dB with the Fixed and Live banks together in a coloured
     room, and next to nothing where the loop's response is already flat (25 – 31 peaks within 3 dB of the
     top in the flat room, 4 in the coloured one).

### 1.6 What the prototype shows [P]

Prototype: `proto/sim.py` + `exp1`–`exp4.py` (numpy / scipy, about 500 lines). It is in `gfx-suppressor/proto/`. It runs at fs 16 kHz, so N =
1,024 (64 ms) and hop 128 (8 ms): the same time and frequency grid as §2.2's N = 3,072 / hop 384 at 48 kHz.

The loop:
- Room: exponentially decaying Gaussian noise, T60 0.5 s, 6 ms direct delay, band-limited 120 Hz – 6 kHz.
  Normalised so that max |H| = 1 (MSG 0 dB).
- Variants: "flat", and "coloured" with +6 dB at 2.8 kHz (Q 2, a mic presence peak), +5 dB at 1.15 kHz (Q 4,
  a wedge resonance) and +4 dB at 180 Hz (Q 3, a body resonance).
- A PA soft clip at +6 dBFS. The pedal sits in the loop, in 64-sample blocks.

Sources:
- noise at −60 dBFS;
- a synthetic sung /a/ (harmonics through formants 700 / 1,220 / 2,600 Hz), six straight notes 220 – 392 Hz,
  and the same notes with 5.5 Hz ±1.2 % vibrato;
- six near-pure sustained tones 523 – 1,319 Hz (2nd harmonic −35 dB: flute or whistle);
- golem's clean guitar DI (`guitar/clean`, resampled).

| Question | Result | Decision |
|---|---|---|
| Reference for "growth": the whole spectrum, or the local floor? | With the whole spectrum, when two modes howl at once each is measured against the other, and neither "grows". The flat-room loop at +3 dB was never caught. With the median of the dB spectrum over ±½ octave around the peak (±3 bins excluded), both were caught | **Local floor** (§2.3) |
| Can a notch be set on detection alone (the published scheme)? | Open loop, no feedback, 12 s per source. Straight voice: **4** notches set. Near-pure tones: **8**. Clean guitar DI: **8**. Vibrato voice: 0. Closed loop: **4 – 6 dB** added stable gain (step test, two seeds, flat and coloured) | Not for music. Kept for **Speech** (§2.4) |
| Does a **trial notch** (−6 dB for 6 frames ≈ 50 ms, confirmed only if the peak's level re the floor then falls ≥ 0.8 dB / frame) separate feedback from tones? | Confirmed notches: straight voice **0**, vibrato voice **0**, near-pure tones **1**, guitar DI **7** (in 12 s). Each rejected trial is a −6 dB, 1/20-octave cut for ~50 ms on the tone | **Yes for voice and pure tones; not yet for guitar** (stretched partials, §2.3) |
| "Growth stopped under the trial" as a confirmation (the howl caught early, still near the floor, stops rising and stays flat)? | Catches feedback very early (flat room +3 dB: the level never rose above −54 dBFS). But it confirmed **9 of 10** trials on near-pure tones, whose attack also stops rising | **Rejected as a confirmation.** Kept as a **provisional** notch, released by the 3 dB step test (§2.4) |
| Provisional notches + the release test | Near-pure tones: 8 provisional notches (−6 dB for ≤ 2.75 s each, then released with no regrowth), 0 promoted. Straight voice: 3 provisional, 1 promoted. Closed loop: added stable gain **1 – 3 dB** (flat and coloured, two seeds). At +3 dB over the MSG (2 – 3 dB over the howl point) in the flat room, the howl reached −32 dBFS before it was confirmed (coloured room: stayed at the floor). At +6 dB both rooms howled for 1 – 4 s before control | The honest state: **safe on voice, too slow and too weak overall**. §3.8 sets the bench gate the coded detector must pass |

Three things in the prototype are cruder than §2: the comb test assumed exact harmonics, the analysis ran at
16 kHz, and there was no onset correlation. §2.3 adds the three cures the prototype pointed to:
inharmonicity-tolerant combs, note-onset and note-end correlation, and growth measured over two time scales.

Read this table with the review's re-run (end of the document). Its synthetic sources have no noise floor
(the local floor is then window leakage), its voice has no jitter, half of the guitar's false notches come
from a rule that takes a peak leaving the tracker for a confirmation, and it rejects a howl that falls
slowly under the trial.

## 2. Design

### 2.1 Signal flow

```
in ─┬──────────────────────────────► [polarity] ─► [Fixed notches 1–6] ─► [Live notches 1–6] ─► [shift] ─► out
    │                                                    ▲                          ▲
    └─► decimate to 44.1/48 kHz ─► STFT (N 3,072, hop 384) ─► peaks ─► tracks ─► features ─► policy (trial / set / lift)
                                         ▲ onset detector (gfx-dsp onset::Flux + Level) ─┘
```

- **Audio path**: up to 12 TPT SVF Bell sections (gfx-dsp `svf`, f64 state), in cascade.
  - An idle section is skipped: a section at 0 dB is bypassed, so the path is bit-transparent with no notch.
  - Then the optional frequency shifter (gfx-dsp `ssb`, on the whole band, §2.6).
  - Reported latency: 0.
- **Analysis path**: the input before any notch. This is the mic signal, the loop's own variable: while a
  notch holds a howl, the input shows the howl decaying, which is what the trial and lift tests read.
  - Decimated by 1, 2 or 4 to the 44.1 / 48 kHz family (88.2 / 96 kHz ÷ 2, 176.4 / 192 kHz ÷ 4), with gfx-dsp
    `oversample`'s polyphase IIR half-band per stage (`Oversampler2x::down`, over 100 dB of rejection). Its
    phase response does not matter to a detector that reads levels, and phase differences at one bin across
    a hop. Its delay is reaction time, not audio latency.
  - So the detector sees the same grid at every rate, and the bench numbers hold from 44.1 to 192 kHz.
  - The analysis band is 60 Hz – 16 kHz, on two grids (§2.2); above 16 kHz nothing is notched.
- **Stereo (2 / 2)**: analysis on (L + R) / 2, the same notches on both channels (a PA feed). A howl in one
  side only is in the sum at −6 dB, detected 6 dB later. That is accepted and documented.

### 2.2 Analysis grid

- **STFT**: gfx-dsp `stft`, periodic Hann, **N = 3,072** at 48 kHz (64 ms; 2,816 is not on the grid, so 3,072
  at 44.1 kHz = 69.7 ms), **hop N / 8 = 384** (8 ms; 8.7 ms at 44.1). One-unit FFTs, scheduled with `due`
  as gfx-spectralcomp does.
  - Bins are 15.6 Hz (14.4 Hz at 44.1). Two howls closer than ~3 bins (≈ 45 Hz) are seen as one: that is
    1/10 octave at 650 Hz, 1/3 octave at 190 Hz.
  - **Below 300 Hz this grid cannot run §2.3** (review, [A]). At 100 Hz (bin 6.4) the local floor's band
    holds no bin once k ± 3 is excluded, and the PNPR neighbours k − 8 fall below bin 0. At 200 Hz the floor
    is the median of 3 bins. The draft's default `lowest` (100 Hz) and its acoustic presets (70 – 80 Hz) sat
    there. The lows get their own grid:
- **Low grid, 60 – 300 Hz**: the analysis stream decimated by 4 again (11.025 / 12 kHz), **N = 1,536**
  (128 ms), **hop 192** (16 ms), bins 7.8 Hz (7.2 at 44.1).
  - PNPR over k ± 3 … k ± 6. Local floor = the median over one octave each side of the peak, k ± 2 excluded
    (8 bins at 60 Hz, 14 at 100 Hz).
  - A candidate at 280 – 320 Hz seen by both grids belongs to the main one.
  - Two howls closer than ~23 Hz merge. The body boom of an acoustic guitar is almost always a single peak
    [I].
  - Decisions there are twice as slow (a 128 ms window). A low mode's growth leaves that time [I, bench
    §3.8 row 5].
- **Every threshold of §2.3 – §2.4 is defined in dB / s and in seconds.** The per-frame figures quoted are the
  main grid's: 1 frame = 8 ms, so 0.4 dB / frame = 50 dB / s and 0.8 dB / frame = 100 dB / s.
  - Why not longer: an 85 ms (4,096) window adds 21 ms to every decision. Why not shorter: 1,536 (32 ms,
    31 Hz bins) cannot tell a voice's 100 Hz-spaced harmonics apart below ~300 Hz, and the harmonic test
    needs that.
- **Frequency estimate**: phase vocoder across the hop. f = (k + wrap(Δφ − 2πk·H/N) · N / (2πH)) · fs / N.
  - Its capture range is ±N / (2H) = ±4 bins, far wider than the peak's lobe.
  - For a stable sinusoid at ≥ 20 dB SNR its error is a fraction of a hertz [I, standard; the prototype's
    howls re-estimated within 0.5 Hz frame to frame, P].
  - Fallback where the phase is unreliable (two peaks in one lobe): a Gaussian fit of the log magnitude
    over three bins, the method gfx-tuner's poly reading uses.
  - The notch centre is the median of the last 4 estimates. A notch of 1/20 octave is 3.6 Hz wide at 100 Hz,
    so 0.5 Hz is enough there, and plenty above.
- **Levels**: L = 10·log10 |X_k|² normalised to dBFS for a sine (window sum). **Local floor** F_k = median of
  the dB spectrum over [k / √2, k·√2], excluding k ± 3 (prototype, §1.6). R_k = L_k − F_k.

### 2.3 Detection: candidates, tracks, features

Per frame:

1. **Candidates**: a local maximum over ±2 bins, between `lowest` and `highest`, above `floor` (dBFS), with
   **PNPR ≥ 15 dB**: L_k over the power mean of bins k ± 4 … k ± 8. That is the published "peakness"
   threshold. A Hann main lobe is ±2 bins, so a pure sinusoid passes easily; noise and vibrato-smeared
   partials do not.
2. **Tracks** (at most 32): a candidate joins the nearest track within 1.2 bins, or starts one. A track dies
   after 3 missed frames. Each track keeps 48 frames (~0.4 s) of f, L and F.
3. **Features** of a track at least **8 frames** old (64 ms, IPMP 8 / 8):
   - **Stable frequency**: std(f) over the last 8 frames < 0.5 Hz + 0.1 % · f. A howl is the steadiest thing
     in the room; vibrato (±1 – 3 %) fails by far; a straight-sung note (jitter ~0.2 – 0.5 %) usually fails
     [I; the prototype's synthetic straight voice had no jitter, so a real voice should do better than it].
   - **Growth, fast scale**: the slope of R over each half of the 8 frames ≥ 0.4 dB / frame (50 dB / s) in both
     halves. Constant growth in dB is IMSD's idea: an attack is concave, feedback is linear in dB.
   - **Growth, slow scale**: over the last 48 frames, the slope of R in each third ≥ 0.05 dB / frame
     (6 dB / s), with a stable frequency throughout. This catches a mode barely over unity that creeps up
     for seconds. The prototype missed those until this was added.
   - **Loud and steady**: L ≥ −25 dBFS with R ≥ 15 dB and a stable frequency (a howl already at
     saturation).
   - **Harmonic comb** (the musical test, PHPR generalised): the candidate is musical if at least **two**
     other current peaks within 30 dB of it fit a common f0 ≥ 70 Hz. Each peak p must fit p ≈ m · f0 · √(1 +
     B·m²) within max(1.5 Hz, 0.3 %), for some inharmonicity B ∈ [0, 4·10⁻⁴] searched on a 9-point grid.
     - The B search is new versus the prototype: guitar strings are stiff, and at m = 20 with B = 10⁻⁴ the
       partial sits 2 % sharp. That is the likely cause of the prototype's guitar false positives [I, to
       verify first, §3.8].
     - Exception: a candidate that is the comb's lowest member, with every partner ≥ 20 dB below it, is not
       vetoed. Those are a clipped howl's own harmonics.
     - **The veto expires** after 50 frames (0.4 s) of continued growth. Feedback can start on a played
       pitch, and a musical partial does not grow linearly for 0.4 s.
   - **Onset correlation** (new, not in the prototype): gfx-dsp `onset::Flux` (shape flux) and `Level` run
     on the analysis stream.
     - A candidate born within ±30 ms of a broadband onset is marked **note-born**. Its fast-growth test
       starts only 40 ms after the onset, past the attack.
     - A candidate whose local floor F falls ≥ 6 dB during a test (the note ended) fails that test.
     - Feedback rises out of the room's own decay or under a held note, with no onset of its own [I].

A track becomes **suspect** when: stable frequency, AND (fast growth OR slow growth OR loud-and-steady), AND
NOT musical (in Music; in Speech the comb test is skipped, as NHS speech detectors do).

`sens` (0 – 100 %) moves the thresholds together, ±6 dB around their 50 % values, as dbx does: PNPR 15 ± 4 dB,
fast growth 0.4 × 2^(±1), floor ±6 dB.

### 2.4 Policy: what a suspect becomes

**Speech** (`content` = Speech): the published NHS behaviour, made faster.
- A suspect gets a **Live notch at −6 dB** at once (van Waterschoot's G_c⁽⁰⁾ = −6 dB [44, 45]).
- Every 4 frames (32 ms) while the peak still grows or stays above the floor + 20 dB, the notch deepens by
  **3 dB**, down to `depth`.
- Prototype: 4 – 6 dB of added stable gain [P]. The cost is notches on sustained tones, which spoken word
  rarely has.

**Music** (`content` = Music, the default): the **trial notch**.
1. A suspect gets a **trial notch at −6 dB** (`width` wide) for 6 frames (~50 ms).
2. The test reads R **on the bins at the notch's frequency** (the largest of the three around it, minus the
   local floor), every frame, whether or not the tracker still lists a peak there. s0 is its slope over the
   6 frames before the notch, s1 its slope under the notch, the first two frames left out (the 20 ms ramp
   and the window).
   - A peak that leaves the tracker is not evidence: a note that ends does that. The draft took it for a
     confirmation, and it made at least 3 of the prototype's 7 false notches on the guitar [P].
   - In every outcome below, a local floor that fell ≥ 6 dB during the test (the note ended) means
     **rejected**.
   - **What to expect** (review, measured on the prototype). A howl e dB over unity grows at e / τ, where τ
     is the loop's group delay at that mode, not its direct delay: 35, 63 and 163 dB / s at +2, +3 and +6 dB
     in the flat room (T60 0.5 s), so τ ≈ 40 – 55 ms. A cut of c dB changes the slope by c / τ: 6 dB is worth
     about 125 dB / s (1 dB / frame) there, and less in a longer room. So a +3 dB howl under the trial falls
     at about 0.5 dB / frame, not at the draft's "hundreds of dB / s".
   - **Still grows** (s1 ≥ +0.3 dB / frame): ladder to −12, then −18 dB, and test again. Feedback far over
     unity outruns a −6 dB notch. A suspect that came in as *loud and steady* does not grow (a howl at the
     PA's limit is flat): it takes the same ladder while it stays flat, and is rejected only when −18 dB
     does not move it.
   - **Falls fast** (s1 ≤ −0.8 dB / frame): **confirmed**. A note does not collapse when 6 dB is taken off
     it. The notch then deepens by 3 dB steps as in Speech.
   - **Responds, but less** (s1 ≤ s0 − 0.2 dB / frame, and not a fast fall: it stopped, or it falls slowly):
     **provisional**. The draft released the notch on a slow fall (−0.8 … −0.3 dB / frame), which is what a
     +3 dB howl does: the prototype let that one reach −32 dBFS. The notch holds −6 dB for 2 s, then runs
     the **release test**: −3 dB every 250 ms. After each release step, the slope of R over the following
     frames (the step's own frame excluded):
     - gradual regrowth (≥ 0.15 dB / frame): the notch goes back to −6 dB and is **confirmed**;
     - no regrowth down to 0 dB: a note. The notch is gone, and that ±1/12 octave is not tried again for 2 s.
   - **Does not respond** (s1 > s0 − 0.2 dB / frame, below the *still grows* line): **rejected**. The notch
     is released over 20 ms, and that ±1/12 octave is not tried again for 0.5 s.
3. The cost of a wrong trial: a −6 dB notch, 1/20 octave wide, for 50 ms on a held tone. A wrong provisional
   costs −6 dB for up to 2.75 s. Both are counted in §3.8: trials per minute, and seconds under a trial or
   provisional notch per minute.
4. These thresholds are the prototype's and the review's arithmetic, not a proven separator: on the guitar
   DI the prototype starts 3 trials per second and confirms 22 % of them [P, review]. §3.8 row 0 measures
   that rate first, and the review lists what to try next, in order.

**Learn** (the `learn` gesture, ring-out). For the soundcheck, with nobody playing: raise the PA until it
rings.
- Policy Speech with no comb test; the ladder starts at −3 dB (finer, the AFS Fixed-mode behaviour).
- The notches go into the Live slots, marked *learning* (`state` 4), and never lift while `learn` is on.
  Learn has all six slots whatever `live_count` says: with `live_count` 0, the ring-out-only setting, it
  would otherwise have nowhere to write.
- When `learn` goes off, those slots become **sticky**. They no longer lift or round-robin, and are reported
  in the live meters until golem copies them into `fix1` … `fix6` (§4.2). The processor then sees a Fixed
  notch equal (±2 %, ±1 dB) to a sticky slot and frees the slot.
  - The hand-over is silent: the Fixed section takes the slot's filter state in that block, and ramps to
    the parameter's own values over 20 ms.
  - A Fixed notch is active when `fixN_hz` ≥ 20 and `fixN_cut` > 0. golem writes `fixN_w`, then `fixN_hz`,
    then `fixN_cut` last: the three may arrive in different blocks, and the cut is the commit.
  - A sticky slot is not available to Live until it is copied or cleared.
- In a host without golem, sticky slots stay until `clear`, a preset load or a reset. They are also kept in
  the plugin's persisted state (`#[persist = "ringout"]`, gfx-cab's precedent), so a DAW session reopens
  with them (§11).

**Lift** (Live notches only): after `lift` seconds without a re-trigger (0 = never), a confirmed notch runs
the same 3 dB release test as a provisional one (AFS2's lift). Regrowth sets it back at its last depth and
restarts its timer.

**Round robin**: when all `live_count` slots are busy, a new confirmed suspect replaces the oldest
non-sticky confirmed notch (AFS2). Trials and provisionals never evict a confirmed notch: they wait.

**Overrun** (review). Past what notches can do, the pedal says so instead of failing in silence: the
prototype's flat room at +6 dB was never brought under control in 6 s, with at least six notches set [P].
- A line that stays above −12 dBFS for 250 ms with a steady frequency and a level that does not fall gets a
  **−12 dB notch at once**, in either `content`, with no trial and no comb test; −18 dB if it has not
  fallen 6 frames later. It is then a provisional notch (held 2 s, release test). A howl at full level for
  a quarter of a second is worse than any false notch.
- When every slot is at work and a suspect still grows, or while such a line lasts, and for 2 s after,
  `state` reads **5, overrun**: golem shows "lower the PA" (§4.2).
- The pedal does not turn the lane down by itself in v1 (Review, for Raph).

**Notch hopping** (the Sabine problem). A narrow notch has phase on its skirts, so the loop can find a new
oscillation just beside it. Handling:
- A new suspect within **1.5 × width** of an existing notch does not get its own slot. The existing notch is
  **recentred** between the two frequencies (log mean) and **widened × 1.5**, capped at 240 ¢ (1/5 octave).
- A Live notch whose howl's frequency drifts by more than width / 4 is recentred: a 20 ms glide of the
  centre in log frequency.
- **Deeper is narrower** (the DFR "High Q" law, §1.2): the width set is the width at the −6 dB depth, and
  the half-depth width shrinks as √(6 / cut) for deeper cuts, never below width / 2. A −18 dB notch is
  therefore 0.58 × as wide at its half-depth points. This keeps the damage around a deep cut small. To be
  checked by ear (§11).

### 2.5 Notch sections

- gfx-dsp `svf` in `SvfMode::Bell` with gain −cut dB, f64 state. The width parameter is the bandwidth
  between the half-depth (dB) points, Moorer's definition as in van Waterschoot.
  - gfx-dsp's Bell is the RBJ peaking response, H = (s² + s·A / Q + 1) / (s² + s / (Q·A) + 1) with A =
    10^(−cut / 40): its half-depth points are exactly 1 / Q apart in the analog domain (read in `svf.rs`).
  - With the bilinear warp: **Q = 1 / (2 · sinh((ln 2 / 2) · (w / 1,200) · ω₀ / sin ω₀))**, ω₀ = 2π f / fs, w
    in cents. At low frequencies 10 ¢ → Q 173, 60 ¢ → 28.9, 240 ¢ → 7.2.
  - Without the ω₀ / sin ω₀ term a 12 kHz notch comes out 36 % too narrow at 48 kHz and 42 % at 44.1 kHz
    [A, review], and §8.2's 3 % fails.
- **Every change ramps** over 20 ms with `set_coefs_ramped`: depth steps, recentring, widening. A notch
  appears and disappears over 20 ms, without the ringing van Waterschoot warns of.
- Numerics: at 192 kHz a 100 Hz notch of 10 ¢ has Q ≈ 173 and g ≈ 0.0016. The TPT SVF in f64 is the
  structure that stays clean there [I; bench check §8.2: a −30 dB notch at 40 Hz, 192 kHz, measured within
  0.2 dB of its design].

### 2.6 Frequency shift (option, `shift`)

- Schroeder's shifter, from gfx-freqshift's engine (gfx-dsp `ssb`, IIR Hilbert pair, zero latency), on the
  **whole band**, as Schroeder's and the PA shifters after it.
  - The draft shifted only above a 1 kHz Linkwitz-Riley split. Around a split a tone is in both bands, one
    copy shifted and one not, and the two beat at the shift rate: at 1 kHz both are at −6 dB, a full-depth
    5 Hz tremolo. So: no split, no crossover (review).
  - With the shift on, a howl no longer sits on one frequency (each trip round the loop moves it up), so
    Live sees fewer steady peaks. The notches then work on what still rings.
- `shift` 0 – 10 Hz, default 0 (off).
- Literature: up to 14 dB reported, about 6 dB before beating is heard (§1.1).
- **For spoken word, sermons, lectures.** Off for music: harmonic relations break, and on a held note the
  singer hears a 5 Hz beat between the room and the PA [V, Svensson via van Waterschoot].

### 2.7 Polarity (`polarity`)

A polarity flip of the lane. Fishman's anti-feedback "phase" switch moves where the acoustic guitar's low boom
sits in phase with the PA [V/F, SOS]. It costs nothing, and golem has no polarity block in a lane today [I].

### 2.8 Bypass, reset, determinism

- `bypass` (nih-plug `make_bypass`): the notches fade out over 20 ms and the output is the input, bit for
  bit. No trial, set, release test or lift runs while bypassed (a trial that cuts nothing proves
  nothing), and the lift timers hold. Since 0.8.7 the analysis stops too once the bypass is settled
  (dormant): only the main grid's window keeps filling, so un-bypassed, the first frame reads a full
  window and a ring is caught within 1 ms of a never-bypassed pedal (As coded, "Dormant bypass").
  Un-bypassing fades the current notches back in.
- No tail, no trails.
- Reset: tracks and Live notches cleared. Fixed notches come from the parameters; sticky slots come back
  from the persisted state.
- Deterministic: no random source. The same input gives the same notches, bit for bit, in both engines.

### 2.9 CPU (estimate, 48 kHz mono)

| Part | Cost |
|---|---|
| Half-band decimators (`oversample`, IIR) | 0 at 48 kHz; one or two allpass stages per input sample at 96 / 192 |
| Low grid: two more half-band stages, a 1,536-point real FFT every 768 samples at 48 kHz | ≈ 0.02 µs / sample |
| STFT: a 3,072-point real FFT every 384 samples (complex 1,536 + twiddles) | ≈ 0.04 µs / sample |
| Peaks, local floors (a running median over ±½ octave, done as a sliding histogram of dB bins), tracks (≤ 32), features, comb search | ≈ 0.05 µs / sample, spikes amortised by the `due` schedule |
| 12 SVF Bells in f64 (idle sections skipped) | ≤ 0.06 µs / sample |
| Shifter, when on (gfx-freqshift: 8 + 8 allpass sections) | ≈ 0.1 µs / sample |
| **Total** | **≈ 0.15 – 0.25 µs / sample**: light. gfx-spectralcomp's comparable STFT detector measured 0.63 µs with 27 bells |

At 192 kHz the analysis is the same (decimated), and the audio sections cost 4× per second: about 0.3 µs per
sample-at-192.

### 2.10 gfx-dsp: reused and new

- Reused: `stft` (FFT, schedule; 3,072 and 1,536 are on its grid), `svf` (Bell, ramps), `onset` (Flux,
  Level), `ssb` (shifter), `oversample` (half-band decimation), `smooth`.
- **No new gfx-dsp module** (review). The draft proposed a `halfband` FIR and a `peaks` module.
  - gfx-dsp already has two half-bands: `oversample`'s IIR one and `grain::HalfBand`, a 51-tap FIR. A third
    would be a duplicate.
  - The running median and the phase-vocoder frequency estimate stay in the crate (`detect.rs`) until a
    second pedal needs them, as gfx-spectralcomp's curve did.
- The detector and the policy live in the crate (`gfx-suppressor/src/detect.rs`, `policy.rs`). They are not
  general DSP.

### 2.11 The hard problems, named

1. **Held tone vs feedback** (§1.6). Synthetic voice and near-pure tones: mostly held by the trial notch in
   the prototype, whose voice has no jitter and no noise floor, so that is not yet evidence for a singer.
   Guitar partials: not solved; the inharmonic comb and the onset correlation are the planned cures,
   unproven. The mic also hears the band (keys, bass, the guitar amp): the draft had no test for that bleed
   (§3.8 row 1b).
2. **Reaction vs safety.** The trial costs ~50 ms. Provisional catches need the release test, so a howl
   caught early is cut at −6 dB for at least 2 s. In the flat room the prototype heard the howl at
   −32 dBFS before control.
3. **Expected gain is small.** 3 – 8 dB is what notches can do (literature). The pedal must say so: the
   Applications and the AI entry say "ring out first".
4. **The ring-out must survive the session.** Fixed notches as parameters, copied by golem from the meters
   (§4.2). Without golem, the persisted fallback.
5. **Detection after a compressor fails.** A compressor flattens the growth, so the pedal goes before any
   comp or limiter in the lane (§4.3).

## 3. Parameters

### 3.1 Decisions

- New block, new ids. Shared ids keep their meaning: `bypass`, `state`, `gr` (contract); `lowest` (gfx-organ /
  gfx-polysynth: the lowest frequency the analysis acts on, Hz; range differs, which the contract allows).
- Linear ranges only. Enums grow at the end. Integers are nih-plug `IntParam`.
- No mode-dependent defaults: `content` owns the detection policy (§2.4), and every user parameter means
  the same in both.
- No EXP-capable parameter: this is a utility. The gestures are footswitch bools.
- Fixed notch parameters are ordinary writable parameters, empty by default (`fixN_hz` = 0).

### 3.2 Front panel

| id | Name | Kind | Range | Default | Unit | Smoothing | Role |
|---|---|---|---|---|---|---|---|
| `sens` | Sensitivity | f | 0 – 100 | 50 | % | read per frame | How readily a peak is called feedback: ±6 dB on every threshold. Lower it if a held note gets notched |
| `depth` | Max Cut | f | 3 – 30 | 18 | dB | per notch, 20 ms ramp | The deepest a notch may go (Live and Learn). A notch goes only as deep as it must, by 3 dB steps |
| `width` | Width | f | 10 – 240 | 60 | ¢ | 20 ms ramp | Notch width at −6 dB, between half-depth points: 60 ¢ = 1/20 octave, 240 ¢ = 1/5. Deeper notches narrow (§2.4) |
| `lift` | Lift After | f | 0 – 600 | 60 | s | — | A Live notch is tested for release after this long without feedback; 0 = never lift |
| `content` | Content | e | Music · Speech | Music | — | at the next frame | Music: trial notches, harmonic and onset tests (sustained notes protected). Speech: notch at once, faster, more gain; held tones may be notched |
| `learn` | Ring-Out | b | off / on | off | — | — | **Gesture.** Hold or latch at soundcheck with nobody playing, raise the PA: each ring becomes a notch that stays (§2.4). Never stored on |

### 3.3 Expert

| id | Name | Kind | Range | Default | Unit | Role |
|---|---|---|---|---|---|---|
| `live_count` | Live Notches | i | 0 – 6 | 0 | — | Slots for automatic Live notches; 0 = Live off (Fixed notches and Ring-Out only). Ring-Out always has the six slots |
| `lowest` | Lowest | f | 60 – 500 | 100 | Hz | No notch below this unless written by hand in the Fixed bank (AFS2's "virtual high-pass") |
| `highest` | Highest | f | 2,000 – 16,000 | 12,000 | Hz | No notch above this |
| `floor` | Floor | f | −90 – −30 | −70 | dBFS | Peaks below this level are never candidates |
| `shift` | Freq Shift | f | 0 – 10 | 0 | Hz | Shifts the whole signal up by this much (Schroeder). Speech only: 5 Hz typical. Breaks harmony on held notes |
| `polarity` | Polarity | b | off / on | off | — | Inverts the lane: moves the acoustic guitar's low boom out of phase with the PA |
| `clear` | Clear Live | b | off / on | off | — | **Gesture**, momentary: on its rising edge, clears every Live, provisional and sticky notch. Never stored on |
| `fix1_hz` … `fix6_hz` | Fixed n Freq | f | 0 – 20,000 | 0 | Hz | 0 = empty. Written by golem after a ring-out, or by hand (a manual notch) |
| `fix1_cut` … `fix6_cut` | Fixed n Cut | f | 0 – 30 | 0 | dB | |
| `fix1_w` … `fix6_w` | Fixed n Width | f | 10 – 240 | 60 | ¢ | |
| `bypass` | Bypass | b | off / on | off | — | Bypass, with a 20 ms crossfade; the policy's clock stops, the analysis sleeps once settled |

Fixed notch parameters glide over 20 ms (frequency in log). They are not limited by `lowest` or `depth`.

### 3.4 Read-only meters

| id | Name | Range | Meaning |
|---|---|---|---|
| `state` | State | 0 – 5 | 0 idle · 1 watching a suspect · 2 trial or provisional notch active · 3 feedback caught within the last 2 s · 4 learning · 5 overrun (out of notches, or a line at full level: lower the PA; §2.4). Shared id `state` |
| `gr` | Max Cut | 0 – 30 dB | The deepest notch currently applied, Fixed or Live (shared id `gr`) |
| `count` | Notches | 0 – 12 | Active notches, Fixed + Live |
| `live1_hz` … `live6_hz` | Live n Freq | 0 – 20,000 Hz | 0 = slot free |
| `live1_cut` … `live6_cut` | Live n Cut | 0 – 30 dB | |
| `live1_w` … `live6_w` | Live n Width | 0 – 240 ¢ | |
| `live1_kind` … `live6_kind` | Live n Kind | 0 – 4 | 0 free · 1 trial · 2 provisional · 3 confirmed · 4 sticky (learned, waiting for golem's copy) |

That makes **27** read-only meters (3 + 6 × 4; the draft counted 33), of the order of gfx-tuner's. They are
plain meters like `gr`, and golem reads only those it shows (§4.2). All four per slot stay: golem's copy
needs the width (a notch widened by a hop is no longer `width`) and the kind (which slots are sticky). The
total is 14 writable parameters + 18 fixed-bank parameters + 27 meters = 59 (the draft counted 19 writable).

### 3.5 Groups (`visuals/data/groups.json`)

```json
"gfx-suppressor": [
  {"id": "detection", "name": "Detection", "custom": null, "params": ["live_count", "lowest", "highest", "floor"]},
  {"id": "fixed", "name": "Fixed Notches", "custom": null, "params": ["fix1_hz", "fix1_cut", "fix1_w", "fix2_hz", "fix2_cut", "fix2_w", "fix3_hz", "fix3_cut", "fix3_w", "fix4_hz", "fix4_cut", "fix4_w", "fix5_hz", "fix5_cut", "fix5_w", "fix6_hz", "fix6_cut", "fix6_w"]},
  {"id": "extras", "name": "Shift & Polarity", "custom": null, "params": ["shift", "polarity"]},
  {"id": "output", "name": "Output", "custom": null, "params": ["clear", "bypass"]}
]
```

`gestures`: `"gfx-suppressor": ["learn", "clear"]`. No `depends`.

### 3.6 Gestures and setup-only

- Gestures (`gesture: true`, default off, never stored on in a preset or scene, never on EXP): `learn`
  (latched by golem's "Ring out" button, §4.2), `clear` (momentary).
- `setup_only` (kept out of scenes and EXP): `content`, `lowest`, `highest`, `floor`, `live_count`, `shift`,
  `polarity`, and all `fixN_*`. A scene must never move a room's notches.

### 3.7 Applications ↔ parameters

See §9. The coding agent builds `content` Music first (the default and the hard case), Learn second, Speech
and shift last.

### 3.8 The prototype gate (before the plugin is coded)

The detector and the policy are coded first in the crate's processor (no nih-plug) and run in gfx-bench's
loop harness (§8.1). **Pass all of these at 48 kHz, then at 44.1 / 96 / 192, before the wrapper, visuals or
presets are written.** The table is the review's: the draft's is kept in the review with the reason for each
change.

Material, for every open-loop row: at least **20 minutes per class** (the takes looped with level offsets
of ±6 dB), always over a noise floor at −60 dBFS. Synthetic voices carry 0.3 % of pitch jitter. Classes:
voice (synthetic straight and vibrato, f0 100 – 400 Hz; Raph's sung takes), near-pure tones (flute,
whistle), guitar (golem's seven DIs as stand-ins; acoustic takes, mic'd and piezo, when they exist), bass
(`finger` / `pick` / `sustain`).

| # | Gate | Pass |
|---|---|---|
| 0 | **The trial's null**, Music, open loop: there a notch cannot change the mic, so every trial is a false alarm and every confirmation is chance | Per class: **≤ 6 trials per minute**, and **≤ 1 % of trials** end confirmed. Prototype on the guitar DI: 180 per minute, 22 % [P] |
| 1 | False notches, Music, open loop, at `sens` 50 **and at 70** (the highest a preset stores) | Voice, guitar, bass: **0 confirmed in the 20 min**, and ≤ 0.5 s per minute under a trial or provisional notch. Near-pure tones: 0 confirmed, ≤ 2 s per minute |
| 1b | Bleed: a voice take with golem's keys (a held organ or pad), bass and guitar DIs mixed 15 dB under it, as a vocal mic hears the band | As row 1 |
| 2 | Added stable gain, read on the frozen notches: after 20 s at each 0.5 dB step, MSG = −max over frequency of the loop's response with the notches in. Compared with the **oracle** on the same room (ideal notches placed greedily on the loop response: same count, width and depth) | Speech and Learn (Fixed only, Live off): **≥ oracle − 1 dB** in every room. Music: **≥ oracle − 2 dB**. Never below 0 dB (a notch must not cost gain). Rooms: §8.1's six, plus the modal one |
| 3 | Reaction, Music, noise source | Step to +3 dB over the howl point: the howl's line never exceeds the broadband noise-driven mic level + **20 dB**, and the first notch (a trial counts) is in within **300 ms** of the peak becoming a candidate. Step to +6 dB: back under that level within **1 s**, and never above −12 dBFS for more than 250 ms |
| 3b | Reaction under a voice (a take at −20 dBFS RMS), +3 dB | The howl's line never exceeds the voice's RMS level |
| 4 | A compressor in the loop, after the pedal (4 : 1, threshold −20 dBFS, 10 / 100 ms): golem's voice lane has one | Rows 2 and 3 hold within 1 dB and 100 ms |
| 5 | Low grid: the *acoustic body* room, a single mode at 110 Hz, then at 220 Hz | Rows 0 – 3, with 600 ms in place of 300 ms |

Why the oracle: the draft asked for 3 – 6 dB in absolute terms, but in its flat room no detector can get
more than 1.6 – 1.7 dB from six 60 ¢ notches, and 4.1 – 4.8 dB in the coloured one [P, review]. An absolute
figure tests the room model; the distance to the oracle tests the pedal.

**What ships, by role** (decided by the review):
- **Ring-out and Speech** need rows 2 – 5 only. They ship when those pass.
- **Music on voice lanes** needs rows 0, 1, 1b and 3 on the voice class. If it fails after the two
  candidates of the review (co-partial control, then dither lock-in) have been tried, the voice presets
  store `live_count` 0 except the two Speech ones, `vocal-rehearsal` becomes a ring-out preset, and that is
  said plainly to Raph rather than tuned around. No third candidate without Raph's word.
- **Music on guitar lanes** needs the same rows on **acoustic takes**, which golem does not have yet: the
  electric DIs are stand-ins and cannot pass the role alone. Until then `roles` is `["voice"]`, the AI
  entry says "ring-out only on guitar lanes", and the guitar default preset is `acoustic-fixed-only`.

## 4. golem integration

### 4.1 Catalogue entry (proposal)

```json
{"type": "feedback-suppressor", "name": "Anti-Feedback", "category": "eq", "engine": "plugin",
 "plugin": "VST3: GoleM FX Anti-Feedback (GoleM)", "short": "AntiFb", "color": "#ffa091",
 "roles": ["voice"],
 "params": [
   {"id": "sens", "name": "Sensitivity", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0},
   {"id": "depth", "name": "Max Cut", "min": 3, "max": 30, "default": 18, "unit": "dB", "fmt": 0},
   {"id": "width", "name": "Width", "min": 10, "max": 240, "default": 60, "unit": "¢", "fmt": 0},
   {"id": "lift", "name": "Lift After", "min": 0, "max": 600, "default": 60, "unit": "s", "fmt": 0},
   {"id": "content", "name": "Content", "type": "enum", "options": ["Music", "Speech"], "default": "Music"},
   {"id": "learn", "name": "Ring-Out", "type": "bool", "default": false}
 ],
 "note": "golem-fx automatic feedback suppressor: narrow notches, zero latency. Ring out first (Ring-Out on, raise the PA, then keep the notches); Live notches catch new feedback and lift. Before any compressor in the lane. Expect 2 - 6 dB more gain before feedback, not miracles. Guitar lanes: ring-out only (v1).",
 "quarantine": "golem-fx only: no original plugin plays this block."}
```

No `exp: true` knob. Category `eq` (it is an automatic notch EQ; golem's `eq` holds `eq` and `eq-graphic`).

### 4.2 What golem-rack must do

1. **The ring-out flow** (UI): a "Ring out" button on the block.
   1. It latches `learn`. golem shows the live meters (`liveN_hz`, `liveN_cut`, `liveN_kind` = 4) as they
      appear.
   2. The user raises the PA until it rings, repeatedly, then stops.
   3. golem un-latches `learn`, then **copies** each sticky slot into the next free Fixed notch: `fixN_w`,
      then `fixN_hz`, then `fixN_cut` last (the cut is the commit, §2.4). With no free Fixed notch the slot
      stays sticky, and golem says so.
   4. golem saves them with the lane, and optionally as a **room profile** that other patches can load.
2. **Never put a `fixN_*` in a scene**, never reset them on a preset load (they are the room, not the sound).
   golem's preset rule "a preset sets every parameter" needs an exception for this block: the `fixed` group
   is not touched by a preset (like the `identity` mechanism, inverted). **To agree with golem-rack.**
3. Show `state`, `count` and `gr`, and blink the block when `state` = 3 (feedback caught): the singer learns
   where they stood. When `state` = 5 (overrun), show **"lower the PA"**: the pedal is out of notches.
4. A footswitch can be mapped to `clear` (momentary). `learn` belongs to the button of point 1 (point 7).
5. Place it **in the loop**: the lane that feeds the room's PA or wedges. Useless on in-ears, recordings and
   the lanes that feed only the stream.
6. A room profile is a room **and a placement**: the Fixed notches hold for one position of the mic and
   the wedges. golem offers "ring out again" (it writes `fixN_cut` = 0, then runs the flow) when the flight
   case moves; a handheld mic relies on Live.
7. `learn` is driven by the "Ring out" button, not mapped to a footswitch by default: left on by a slip of
   the foot, it notches every held note and keeps the notches (Review, for Raph).

### 4.3 Position, and what golem.fm's AI should know

- Voice lane: gate → **suppressor** → de-esser → pitch correction → comp. The suppressor goes before any
  compressor or limiter, because those flatten the growth it detects. After the gate is fine.
- Acoustic guitar: first in the lane, or right after gfx-acoustic.
- One instance per mic lane, not on the master bus: per-lane detection knows which mic rings, and does not
  notch the whole band.
- Speech for spoken word, Music for singing and instruments.
- `shift` only on spoken-word lanes.
- It is a safety block: off-the-shelf presets, never a sound choice. The AI may add it to a voice lane of a
  rehearsal / live patch with PA monitoring, inserted on (default preset).

## 5. Factory presets

For `presets/gfx-suppressor.json`, type `feedback-suppressor`. `level_db` 0 (notches only, no level change).
None stores a gesture on. No Fixed notches in any preset (they are a room's, §4.2). Genres: utility presets
span families, and each lists the most fitting ones.

```json
[
  {"id": "vocal-rehearsal", "type": "feedback-suppressor", "name": "Vocal mic, rehearsal room",
   "desc": "Live notches on a sung vocal: sustained notes protected, up to 18 dB cuts, lift after a minute",
   "inst": "voice", "genres": ["rock", "pop", "punk"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["subtle"], "default": true,
   "params": {"content": "Music", "sens": 50, "depth": 18, "width": 60, "lift": 60, "live_count": 6, "lowest": 100}},
  {"id": "vocal-wedges-loud", "type": "feedback-suppressor", "name": "Vocal into loud wedges",
   "desc": "More sensitive, deeper live notches for a singer close to the wedges; held notes still tested first",
   "inst": "voice", "genres": ["rock", "metal", "punk"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["aggressive"], "default": false,
   "params": {"content": "Music", "sens": 65, "depth": 24, "width": 60, "lift": 120, "live_count": 6, "lowest": 120}},
  {"id": "vocal-ballad-gentle", "type": "feedback-suppressor", "name": "Gentle on a ballad vocal",
   "desc": "Less sensitive, narrow, shallow notches: long held notes and soft singing left alone",
   "inst": "voice", "genres": ["pop", "folk", "jazz"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["subtle"], "default": false,
   "params": {"content": "Music", "sens": 35, "depth": 12, "width": 40, "lift": 30, "live_count": 4, "lowest": 120}},
  {"id": "choir-backing-vox", "type": "feedback-suppressor", "name": "Backing vocals, shared mic",
   "desc": "Live notches for backing singers on one mic: straight-tone harmonies protected, quick lift",
   "inst": "voice", "genres": ["pop", "rock", "folk"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": [], "default": false,
   "params": {"content": "Music", "sens": 40, "depth": 15, "width": 60, "lift": 20, "live_count": 6, "lowest": 150}},
  {"id": "speech-talkback", "type": "feedback-suppressor", "name": "Spoken word, fast",
   "desc": "Speech policy: notches set at once and deepened fast, for announcements and talk between songs",
   "inst": "voice", "genres": ["other"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": [], "default": false,
   "params": {"content": "Speech", "sens": 60, "depth": 24, "width": 80, "lift": 60, "live_count": 6, "lowest": 120}},
  {"id": "speech-shift-5hz", "type": "feedback-suppressor", "name": "Speech + 5 Hz shift",
   "desc": "Speech notches plus a 5 Hz upward shift of the whole signal (Schroeder): more gain on a lectern mic",
   "inst": "voice", "genres": ["other"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": [], "default": false,
   "params": {"content": "Speech", "sens": 60, "depth": 24, "width": 80, "lift": 60, "live_count": 6, "lowest": 120, "shift": 5}},
  {"id": "acoustic-gtr-mic", "type": "feedback-suppressor", "name": "Acoustic guitar, mic'd",
   "desc": "Live notches for a mic'd acoustic: harmonic test on, notches down to 80 Hz for the body boom",
   "inst": "guitar", "genres": ["folk", "rock", "pop"], "gain": "clean", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["subtle"], "default": false,
   "params": {"content": "Music", "sens": 45, "depth": 18, "width": 60, "lift": 120, "live_count": 4, "lowest": 80}},
  {"id": "acoustic-gtr-piezo", "type": "feedback-suppressor", "name": "Acoustic piezo, body boom",
   "desc": "Few, wider notches low down for a piezo or soundhole pickup's top resonance; polarity flip available",
   "inst": "guitar", "genres": ["folk", "pop", "blues"], "gain": "clean", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["warm"], "default": false,
   "params": {"content": "Music", "sens": 50, "depth": 15, "width": 120, "lift": 0, "live_count": 3, "lowest": 70, "highest": 4000},
   "notes": "Body feedback sits at 80 - 250 Hz and rarely moves: wider notches that never lift. Try Polarity first"},
  {"id": "acoustic-fixed-only", "type": "feedback-suppressor", "name": "Ring-out only, no live",
   "desc": "Fixed notches from the ring-out only; nothing is notched during the song",
   "inst": "guitar", "genres": ["folk", "jazz", "classical"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["subtle"], "default": true,
   "params": {"content": "Music", "live_count": 0},
   "notes": "The pros' way: ring out at soundcheck, then no live decisions at all"},
  {"id": "harmonica-mic", "type": "feedback-suppressor", "name": "Harmonica / bullet mic",
   "desc": "Live notches for a cupped harp mic into an amp or PA: less sensitive, held reeds protected",
   "inst": "any", "genres": ["blues", "folk", "rock"], "gain": "crunch", "use": "utility", "refs": [], "level_db": 0,
   "tags": [], "default": false,
   "params": {"content": "Music", "sens": 35, "depth": 18, "width": 80, "lift": 60, "live_count": 4, "lowest": 150}},
  {"id": "flute-sax-mic", "type": "feedback-suppressor", "name": "Flute or sax mic",
   "desc": "Least sensitive live notches for near-pure wind tones; ring out first and lean on the Fixed notches",
   "inst": "any", "genres": ["jazz", "latin", "pop"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["subtle"], "default": false,
   "params": {"content": "Music", "sens": 25, "depth": 12, "width": 40, "lift": 30, "live_count": 3, "lowest": 200}},
  {"id": "rehearsal-safety-net", "type": "feedback-suppressor", "name": "Rehearsal safety net",
   "desc": "Maximum live protection for an unattended rehearsal PA: wide, deep, slow to lift",
   "inst": "any", "genres": ["rock", "metal", "punk"], "gain": "any", "use": "utility", "refs": [], "level_db": 0,
   "tags": ["aggressive"], "default": false,
   "params": {"content": "Music", "sens": 70, "depth": 30, "width": 90, "lift": 300, "live_count": 6, "lowest": 90}}
]
```

Defaults: `vocal-rehearsal` for (feedback-suppressor, voice), `acoustic-fixed-only` for (…, guitar). None
for `any`.

**v1 bank (review)**: ten presets. `acoustic-gtr-mic` and `acoustic-gtr-piezo` store Live notches on a
guitar lane, which §3.8 does not allow yet: they stay in this document and are **not exported** until the
guitar gate passes on acoustic takes (`acoustic-gtr-mic` then takes the guitar default back). A preset
whose `sens` is above the highest value at which §3.8 row 1 passes is lowered to that value before the
export (`vocal-wedges-loud` 65, `rehearsal-safety-net` 70). No references: an anti-feedback block has no artist sound. Levelling before a tag (presets/README)
is trivially met: with no feedback and no tone the output is the input (to be confirmed by
`tools/preset-levels.py`). The renders are noted where a trial fired.

## 6. golem.fm AI guide entry (`visuals/data/ai.json`)

```json
"gfx-suppressor": {
  "purpose": "Automatic feedback suppressor: narrow zero-latency notches, a ring-out (Fixed) bank and Live notches that test held notes before cutting.",
  "roles": ["voice"],
  "position": "input",
  "position_note": "voice: after the gate, before de-esser and any compressor; one per mic lane that feeds the room's PA",
  "pairs_well_with": [
    {"id": "gfx-gate", "why": "gate first is fine; the suppressor still hears feedback build under a held note"},
    {"id": "gfx-acoustic", "why": "acoustic lane: ring out with it right after gfx-acoustic; no Live notches there in v1"}
  ],
  "avoid": [
    {"id": "gfx-comp", "why": "a compressor before it flattens the growth it detects: put the comp after"},
    {"id": "gfx-limiter", "why": "a limiter before it hides a building howl: limiter after"},
    {"id": "gfx-spectralcomp", "why": "evens out the very peaks it must find: spectral comp after it, never before"}
  ],
  "cpu": "light",
  "cpu_note": "design estimate 0.15 - 0.25 us/sample at 48 kHz mono (STFT detector + 12 notch sections); to be benched",
  "setup_only": ["content", "lowest", "highest", "floor", "live_count", "shift", "polarity",
                 "fix1_hz", "fix1_cut", "fix1_w", "fix2_hz", "fix2_cut", "fix2_w", "fix3_hz", "fix3_cut", "fix3_w",
                 "fix4_hz", "fix4_cut", "fix4_w", "fix5_hz", "fix5_cut", "fix5_w", "fix6_hz", "fix6_cut", "fix6_w"]
}
```

Rules for the AI's prompt, in `rules`' form (`id`, `text`, `applies_to`):

```json
[
  {"id": "suppressor-pa-lanes-only", "text": "Add the feedback suppressor only to a mic lane whose output reaches a PA or wedges in the room (rehearsal, live); never to studio or stream-only patches, never as a tone tool.", "applies_to": ["gfx-suppressor"]},
  {"id": "suppressor-speech-presets", "text": "Choose its speech-* presets for spoken word only; a sung voice takes a vocal-* preset.", "applies_to": ["gfx-suppressor"]},
  {"id": "suppressor-guitar-ring-out", "text": "On an acoustic guitar lane use feedback-suppressor/acoustic-fixed-only: the ring-out notches only.", "applies_to": ["gfx-suppressor"]}
]
```

## 7. Visuals

- **Category `eq`**, **finish anodized** (the eq family's default; no `CRATE_FINISH` entry needed).
- **Crate hue `#ffa091`, earplug coral** (review): the colour of a foam earplug, the other thing a
  rehearsal room hands out against a howl. `METAL_CRATE_HUE['gfx-suppressor']`.
  - The draft's safety orange `#ff7722` is ΔE\*ab **15** from the drive family's `#e04a00`, not 32: the 32
    is its distance from the thrash drive red `#c8160e`. The two oranges would sit side by side whenever a
    board is forced to anodized [A, review: CIELAB D65, CIE76, the 28 hues of `golem-pedals.js` and the four
    crate hues proposed today].
  - `#ffa091` (L\* 75): ΔE\*ab **34** from gfx-polysynth's rose, 34 from gfx-fuzz's copper, 35 from
    gfx-tape's champagne, 45 or more from every other, the drive orange (52) and today's arp mint,
    chartreuse and ebony included. The suite's minimum is 33.
  - A search of the whole orange sector (hue 25 – 75°, chroma ≥ 35) finds nothing better than 34: the
    warning colours are taken by drive, utility, ringmod and copper.
  - Fallback if a parallel design lands near it: no crate hue, the eq family's blue `#0058e0` (gfx-mbcomp's
    precedent in the slate), told apart by its motif.
- Light body (L\* 75), so a dark rune: `RUNE_LIGHT['gfx-suppressor'] = '#3a0c00'` (burnt umber), contrast
  8.7 : 1 on the body [A, review].
- **Motif `notches`** (new case in `motifParts`, drawn with `line()`: engraved on anodized, yellow lined in
  black on thrash): *howls caught and cut*.
  - Two fields, left and right of the cartouche, in the rune band (as `saws`, `drawbars`), clear of the
    knob grid.
  - In each field, a level line at y = cy − ch / 4 runs across. That is the flat response.
  - **Three narrow V cuts** hang from it: each is 3 px wide at the line, depths .35, .9 and .6 × ch from left
    to right (the right field .6, .3, .85: not a repeated stamp), with the tip rounded (a 1 px flat).
  - Above each cut, at the same x, a **faint spike** (opacity .35): a thin triangle from the line up by .5 ×
    the cut's depth. That is the peak the notch removed.
  - Between the cuts the line is straight: the rest of the voice untouched.
  - Distinct from `curve` (gfx-eq: one smooth curve over a grid), `dips` (gfx-ducker: level drops over four
    beats), `skyline` (gfx-spectralcomp: bars cut at a sloped line), `scale` (gfx-geq) and `clamp`.
- **Face** (`visuals/data/faces.json`):

  ```json
  "gfx-suppressor": {"name": "Anti-Fb", "blocks": ["feedback-suppressor"], "knobs": ["sens", "depth", "width", "lift"], "selectors": ["content"], "toggles": ["learn"], "category": "eq"}
  ```

  Four knobs, the content selector, the Ring-Out toggle (the footswitch). That is gfx-deesser's layout plus a
  selector.
- **Glyph** `visuals/glyphs/feedback-suppressor.svg` (24 × 24, `fill="none" stroke="currentColor"
  stroke-width="1.8"`, round caps and joins, label "Feedback suppressor (gfx)"). A **flat response with one
  deep narrow notch**, and on each side a small ring wavelet: the howl that was cut.

  ```
  <path d='M2.5 6.5H10L12 19l2-12.5h7.5'/>
  <path d='M4.5 11.5c.8-1.5 1.7-1.5 2.5 0M17 11.5c.8-1.5 1.7-1.5 2.5 0' opacity='.5'/>
  ```

  Distinct from `eq` (a curve with two handle dots), `deesser` (S with a slash), `gate` (a step) and `tuner`.
  `uni`: "⩛" (U+2A5B) as the text fallback [proposal].
- No maker's livery, logo or trademark name.

## 8. Bench suite (on top of gfx-bench's common checks)

### 8.1 New in gfx-bench: the feedback-loop harness

Generic, so later pedals can use it: `gfx-bench loop <effect> --room <spec> --source <wav|synthetic>
--gain <dB|ramp>`.

- **Room**: a seeded synthetic IR.
  - Exponentially decaying Gaussian noise, T60 0.3 / 0.6 / 1.2 s.
  - Direct delay 3 / 8 / 15 ms, plus a **hardware latency** 3 / 6 / 12 ms (golem's interface round trip
    belongs in the loop delay: it sets how fast a howl grows).
  - Band-limited 100 Hz – 8 kHz, normalised so that max |H| = 1 (MSG 0 dB at gain 0).
  - Colourings: *flat*; *vocal wedge* (+6 dB 2.8 kHz Q 2, +5 dB 1.15 kHz Q 4); *acoustic body* (+8 dB at
    110 and 220 Hz, Q 5).
  - **Modal** (review): 30 decaying sinusoids at seeded frequencies and levels (a spread of 10 dB) over a
    diffuse tail 12 dB under them. A close mic and wedge have a few dominant peaks, which a diffuse tail
    alone never shows.
  - **Moving** (review): the direct delay modulated by ±0.5 ms over 2 s, a handheld mic: for the recentring
    and lift checks.
  - **A compressor in the loop** (review): optional, after the processor (§3.8 row 4).
- **Loop**: the processor in blocks of 32 samples (always shorter than the loop delay), then the forward
  gain, then a PA soft clip (tanh at +6 dBFS), then the room, back to the input.
- **Measures**:
  - **Added stable gain** (ASG): at each 0.5 dB step, after 20 s, the notches are frozen and the MSG is
    read on the loop's response with them in (−max over frequency of |G · H · N|). ASG = that MSG with the
    pedal minus without. The draft's "stable for 8 s" passes a howl that grows by 2 dB / s.
  - **Oracle**: the same room with ideal notches placed greedily on the loop response (the highest peak
    gets a notch or 3 dB more, up to the count, width and depth in use). `proto` of the review: a few lines
    of numpy.
  - **Reaction**: at +3 and +6 dB over the howl point, the peak howl level over the noise-driven level, and
    the time to the first confirmed notch.
  - **Trials per minute**, the share of trials that end confirmed, and the **seconds per minute** under a
    trial or a provisional notch (§3.8 rows 0 and 1). Also the integral of all cuts in dB × s, split into
    confirmed / trial / provisional.
  - **Spectral distortion** SD (van Waterschoot eq. 111, ERB-weighted log-spectral distance) between input
    and output, in the open loop.

### 8.2 Checks

Each check at 44.1 / 48 / 96 / 192 kHz.

| Check | Pass |
|---|---|
| Transparency | No feedback, a source with no tones (pink noise, drums DI): output = input bit for bit (no section active) |
| Latency | 0 reported; impulse response peak at sample 0 with every Fixed notch set |
| Notch accuracy | Fixed notch at 40 Hz, 1 kHz, 12 kHz; 10, 60 and 240 ¢; 3 and 30 dB: centre within 0.2 %, depth within 0.2 dB, half-depth width within 3 % (§2.5's formula holds within 0.5 % up to 16 kHz at 44.1 kHz [A, review]) |
| Ramps | Depth step 0 → 18 dB and recentring by 1/12 octave under a 1 kHz sine: no step, sidebands ≤ −60 dBc |
| Frequency estimate | Synthetic howl (exponential sine in noise, 60 – 12,000 Hz): notch centre within 0.3 Hz + 0.1 % |
| The gate of §3.8 | As stated there: false notches, ASG (Music and Speech), Learn ≥ 6 dB, reaction |
| Notch hopping | Coloured room with two loop peaks 1/15 octave apart: one widened notch, not two; no howl slipping to the skirt over 30 s at +4 dB |
| Lift | After a confirmed howl, gain lowered by 6 dB: the notch is released within `lift` + 2 s; gain kept: the release test re-sets it, and the howl never exceeds the floor + 12 dB during the test |
| Round robin | Seven distinct howls with `live_count` 6: the oldest confirmed is replaced, sticky slots never |
| Learn | Learn on, ramp until five rings, Learn off: five sticky slots with `liveN_kind` = 4, the same with `live_count` 0; Fixed params written equal to them, `fixN_w`, `fixN_hz` and `fixN_cut` in three separate blocks → the slots are freed and the response is unchanged (null ≤ −80 dB) |
| Clear | `clear` rising edge: every Live, provisional and sticky slot freed within 20 ms, no click |
| Shift | 1 kHz → 1,005 Hz and 200 Hz → 205 Hz at `shift` 5; a steady tone comes out with no amplitude modulation (≤ 0.1 dB); image ≤ −80 dB (gfx-freqshift's figures) |
| Overrun | Flat room at +6 dB, Music: `state` 5 within 500 ms of the line passing −12 dBFS, the −12 dB notch in within 250 ms of it; `state` leaves 5 within 2 s of the gain coming down by 6 dB |
| Bypass | A howl grown while bypassed: no trial, no set, no lift timer moves; un-bypassed, the detector acts within row 3's times |
| Stereo | 2 / 2: the same notches on both channels; a howl on L alone caught (6 dB later than mono, stated) |
| CPU | ≤ 0.5 µs / sample mono at 48 kHz with 12 notches and shift on |
| Determinism | Two renders bit-identical |

### 8.3 Listening renders

- Open loop, Music, at defaults and at `sens` 70:
  - golem's guitar DIs (clean, lead-clean, funk, lead) and the bass DIs;
  - Raph's sung phrase (gfx-golem's listening voice), plus the voice DIs when recorded;
  - flute and whistle samples.
- Blind A / B against bypass (gfx-bench `blind`). **Pass**: the listener cannot pick the processed take
  above chance on the voice and guitar takes.
- Closed loop renders (harness output) at +3 dB, Music and Speech, for Raph to hear what a caught howl
  sounds like.
- **Real rehearsal room** (Raph, the flight-case golem): ring out with Learn, then sing and play at the
  last stable gain + 3 dB for a full song. Count the howls heard and the notches that did not belong
  (`liveN_*` logged by golem).

## 9. Applications

| Use | Settings to start from | The feature that matters |
|---|---|---|
| Rehearsal, singer into wedges | Ring out with `learn` at soundcheck; then `vocal-rehearsal` (Music, sens 50, depth 18, lift 60 s) | Fixed notches do the bulk; Live catches the singer stepping into the wedge; held notes get a trial, not a cut |
| Singer who moves (handheld mic, walks past the wedge) | `vocal-wedges-loud`, lift 120 s | Lift with release test: the notch goes when the singer steps back, returns if needed |
| Ballad, long straight notes | `vocal-ballad-gentle` (sens 35, depth 12, width 40 ¢) | Harmonic + onset tests and the trial notch protect a held note |
| Mic'd acoustic guitar | v1: ring out, then `acoustic-fixed-only`. After the guitar gate: `acoustic-gtr-mic` (lowest 80 Hz) | The Fixed notches on the body resonance. Later: the inharmonic comb (stiff strings), Live on the low grid |
| Piezo acoustic, low boom | `polarity` first; ring out with `width` 120 ¢, then `acoustic-fixed-only`. After the guitar gate: `acoustic-gtr-piezo` | Wide, permanent low notches; polarity moves the boom out of phase |
| Spoken word between songs, a lectern | `speech-talkback`; `speech-shift-5hz` for a lecture | Speech policy (no trial: fast), optional Schroeder shift |
| Purist / pro engineer | `acoustic-fixed-only` (live_count 0) after a ring-out | No live decisions: only the room's notches |
| Manual notch EQ | Write `fix1_hz` / `fix1_cut` / `fix1_w` by hand, live_count 0 | The Fixed bank as six surgical cuts (a known ringing frequency of a wedge) |
| Unattended rehearsal PA | `rehearsal-safety-net` | Deep cuts, slow lift; a howl at full level is cut without a trial, and past six notches `state` 5 asks for less PA |
| Flute, sax, harmonica mics | `flute-sax-mic` / `harmonica-mic` (sens 25 – 35) | The near-pure-tone case: least sensitive Live, lean on the ring-out |
| A room saved | golem copies the ring-out into `fix*`, saves it as the room profile | Fixed notches as parameters: recalled with the patch, never touched by presets or scenes |

## 10. Positioning

- Against **dbx AFS2 / Behringer FBQ / Shure DFR / Sabine FBX**: the same Fixed + Live class, inside the lane,
  with zero latency. What it adds:
  - per-mic detection, not a mix bus;
  - a trial notch and harmonic / onset tests aimed at held notes, the class's known weakness (dbx: flute);
  - the room saved with the patch.
  Not claimed: more gain than notches can give (≤ ~8 dB in practice, literature), nor faster live catching
  than a Speech-mode hardware unit: our Music policy trades reaction for safety, and says so.
- Against **Waves X-FDBK**: the same ring-out-first stance, with Live protection that tests before cutting.
- Against **Alpha Labs De-Feedback**: not comparable in kind. That one is a voice-separation model at ~5 ms
  and a third of a core, which is beyond golem's budget and its zero-latency rule.
- Against **acoustic pedals (Fishman Aura, Boss AD-10)**: more notches (6 + 6 vs 2 – 3), held notes tested,
  polarity included. No preamp, EQ or body modelling: gfx-acoustic and gfx-eq do those.

## 11. Open questions

For the reviewer:
1. **The confirmation policy.** Trial-and-fall is safe but costs gain (1 – 3 dB [P] vs 4 – 6 dB without it).
   Is the provisional + release test the right middle? Or should Music use a **phase probe**: a trial notch
   offset from the peak by width / 4, so the loop phase changes and a howl's frequency moves, while a
   source tone's does not [I]? The prototype did not try it. A room mode's steep phase makes the shift
   small (~0.5 Hz estimated), so it may not be measurable within 50 ms.
2. **The guitar false positives**: are the inharmonic comb and the onset correlation enough? Or should
   `roles` be voice-only in v1 (§3.8's fallback)?
3. **Fixed bank as parameters, copied by golem from the meters** (the contract's only out channel), plus a
   persisted fallback. The alternative is the fork letting the processor emit changes to writable
   parameters (VST3 output parameter changes), which would make golem's copy unnecessary. Which does
   golem's nih-plug fork allow?
4. **33 meters.** Should the `liveN_w` / `liveN_kind` meters go (only `_hz` and `_cut` shown), and golem
   copy the width as `width`?
5. **The deeper-is-narrower law** (√(6 / cut)): keep, or keep the width constant (the "Low Q" law)?
6. **Hue**: reconcile with the six other new pedals (§7).
7. A later version with **AFC on the key bus** (the PA feed as reference): worth a research item?

For Raph:
1. **Name**: "Suppressor" (working), "Anti-Feedback", "Ring-Out" or "Howl Guard"? Face label options: "Anti-Fb",
   "Suppress".
2. **The rehearsal flow**: is a "Ring out" button in golem (latch, raise the PA, keep) how you want to work in
   the flight case? Should golem keep a **room profile** per rehearsal space?
3. **Voice DIs**: the gate needs your sung phrase and, ideally, a few straight-tone held notes, a whistle, and
   an acoustic guitar DI. golem's di-refs have none of those yet.
4. **Speech vs Music by default** on a voice lane: Music protects your held notes but reacts more slowly. For
   a rehearsal room, is a short howl now and then acceptable in exchange?

## As coded (v0.1.0, 2026-12-25)

Files: `src/lib.rs` (parameters, the section pool, the audio path), `src/detect.rs` (grids, candidates, tracks,
features), `src/policy.rs` (the slots' state machines), `src/plugin.rs` (VST3), `src/tests.rs` (14 tests).
gfx-bench: `src/suppressor.rs` (the closed-loop harness, the gate) and the `loop` / `suppressor` commands.
Nothing added to gfx-dsp.

### The gate, measured (48 kHz unless said)

`gfx-bench suppressor gate --rows 0,1,1b,2,3,3b,4,5 --minutes 20` (rooms seeded, deterministic).

**Rows 0 / 1 / 1b, open loop, Music, 20 min per class over a −60 dBFS floor** (row 0: ≤ 6 trials / min and
≤ 1 % confirmed; row 1: 0 confirmed and ≤ 0.5 s / min under a trial or provisional notch):

| Class | sens | trials / min | confirmed share | confirmed | s / min | Result |
|---|---|---|---|---|---|---|
| voice (synthetic, jitter 0.3 %, half straight notes) | 50 / 70 | 1.5 / 1.5 | 0 % | 0 | 0.28 | pass |
| near-pure tones | 50 / 70 | 14.9 / 13.6 | 24 / 23 % | 73 / 63 | 30 / 26 | fail |
| guitar (golem's 7 DIs) | 50 / 70 | 1.7 / 1.8 | 6 / 8 % | 2 / 3 | 0.75 / 1.0 | fail |
| bass (3 DIs) | 50 / 70 | 7.3 / 12.1 | 4 / 5 % | 6 / 12 | 4.5 / 8.9 | fail |
| bleed, row 1b (organ pad chords) | 50 / 70 | 2.0 / 1.6 | 25 / 34 % | 10 / 11 | 1.8 / 1.5 | fail |

Voice is synthetic: **pending Raph's takes** (`--voice <wav>`, several allowed). Rates: voice passes rows 0 / 1 at
44.1 and 96 kHz (2 min); at 192 kHz row 0 passes and row 1 fails on time (3.5 trials / min, 0.67 s / min, 0
confirmed). The bleed's confirmed notches are a partial pair beating at 0.9 Hz (the 3rd harmonic of the root
against the 2nd of the fifth): it regrows after a release step whatever the notch does. Candidate A cannot see
it; B is the candidate for it.

**Row 2, added stable gain** (20 s steps of 0.5 dB; ASG = the MSG on the notches at the highest step that ended
with the mic's last 2 s under −40 dBFS; within 1 dB of the oracle for Speech and Learn, 2 dB for Music):

| Room | Oracle (6 × 60 ¢, 18 dB) | Learn | Speech | Music |
|---|---|---|---|---|
| flat T60 0.3 s | 2.6 | 1.9 | 0.0 (fail) | 1.3 |
| flat T60 0.6 s | 1.2 | 1.2 | 0.7 | 1.1 |
| flat T60 1.2 s | 1.0 | 0.6 | 0.1 | 0.6 |
| wedge T60 0.3 s | 2.9 | 3.0 | 2.7 | 2.9 |
| wedge T60 0.6 s | 3.1 | 1.8 | 1.8 (fail) | 1.0 (fail) |
| wedge T60 1.2 s | 2.3 | 2.1 | 1.3 | 2.3 |
| modal T60 0.6 s | 3.0 | 0.0 (fail) | 0.0 (fail) | 0.0 (fail) |

Row 4 (gfx-comp in the loop): within 1 dB of the run without it everywhere but Music in the wedge T60 1.2 s room
(0.8 against 2.3).

**Rows 3 / 3b / 4 / 5, reaction** (step at 5 s from 3 dB under the bare loop's howl point; see the bench note
below for why the howl point and not the MSG proxy):
- Music, noise: first notch 0.06 – 0.13 s after the howl's birth (≤ 0.3 s) in every room, low grid 0.13 – 0.16 s
  (≤ 0.6 s); controlled under the oracle in every room (line −6.5 … +5.1 dB re the noise-driven level, ≤ 20);
  overrun warning (`state` 5) 0.0 – 0.31 s after the line passes −12 dBFS, except the wedge room (0.91 s).
- Speech, noise: the same timing and control; overrun 0.0 s everywhere (out of notches is an overrun).
- **3b, Music under a voice: fails** (the line ends +1.4 … +7.1 dB over the voice's RMS in the flat and wedge
  rooms, first notch 0.74 – 1.33 s). Speech under a voice passes control (−2.6 … −0.4 dB, first notch 24 – 104 ms).
- Row 4 (comp in the loop) passes timing and control for both policies.

### What the Music fallback means

The review's stop rule: the body's trial, then A (co-partial control), then B (dither lock-in); if Music still
fails rows 0 – 1 on voice, it ships off. The body and A are built; Music passes rows 0 / 1 on the synthetic voice
but fails 1b (bleed) and 3b (control under a voice), the rows that a vocal mic in a rehearsal room lives in.
Raph's decision applies: **ring-out only by default** (`live_count` 0), not Speech. Music stays selectable
(`live_count` > 0 with `content` Music) for whoever tests it; B, and the rows on Raph's takes, decide v2.

### Deviations from the design

| What | Design | Coded | Why |
|---|---|---|---|
| Trial length | 6 frames, reading from 1.5 | **12 frames, reading from 5.5** | The 64 ms window and the loop delay: the first frames still read the level before the notch (row 0 on voice failed with 30 % confirmed) |
| Release test | slope from 1.5 frames after the step | from **8.5 frames** (the whole window) | A steady source came back by the 3 dB step inside the window and read as a regrowth |
| Candidate A | the review's option | **built**: the co-partial level (power over the floor span, k ± excl + 1 left out) must not fall with the trial's fall by more than half, nor rise with a regrowth | Stop rule |
| Comb test | over the candidates | over **every local peak** above the floor (≤ 256, 60 Hz – 8 kHz) | A voice's harmonics fail PNPR, so the comb never saw them |
| Harmonic veto expiry | on loud-and-steady | only while the track grows (0.4 s of growth) | A sung note is loud and steady |
| `live_count` default | 6 | **0** | The Music fallback |
| Speech, round robin | evicts the oldest | evicts **and enters `state` 5** | Out of notches is an overrun (§3.4) |
| `polarity` | instant | 20 ms ramp through 0 | gfx-bench's step check (−25 dB burst) |
| FFT | gfx-dsp `stft` scheduling | `realfft` directly, two grids (N 3,072 / hop 384; low: ÷ 4, N 1,536 / hop 192) | The detector needs the raw spectrum per frame, not overlap-add |
| Notch sections | gfx-dsp `svf` Bell | own TPT SVF Bell in f64 (the same arithmetic), a pool of 16 sections bound to slots by a `uid` | 20 ms linear coefficient ramps per section, idle sections skipped so the path stays bit-transparent |
| Trial slot | inside `live_count` | a hidden 7th slot for trials | A trial must not take a confirmed slot |
| Overrun read | `state` 5 | also an event `State5` in the log (at most every 0.25 s) | The bench reads it |

### gfx-bench: the closed-loop harness

`gfx-bench loop gfx-suppressor|none --room flat|wedge|modal|body110|body220[:t60] --source noise|voice|tones|organ|<wav>
--gain dB|a:b|a@t:b --secs --sr --set id=value --comp`: a seeded room IR (direct + early reflections + a diffuse
tail, one high-pass at 100 Hz, one low-pass at 8 kHz, colourings), normalised to max |H| = 1, convolved by
uniformly partitioned overlap-save (B 128), a soft-clipping PA (2 tanh(g y / 2)), the pedal (or gfx-comp after
it) in the loop. `gfx-bench suppressor gate|open` runs the rows above.

**Finding: the MSG proxy max |H| is not the howl point.** The loop howls where the phase turns to 0 at a peak of
|H|, and the bare loops here howl 0.5 – 2.75 dB over the proxy (bisection, 0.25 dB, 8 s runs). Read against the
proxy, every step read as stable and the first ASG measure gave 0 everywhere. The reaction rows now step from
the bare loop's own howl point, and the ASG is read on the controlled steps. The oracle (greedy ideal notches on
|H|) is still a proxy figure: the howl-point oracle would sit higher.

### Dormant bypass (2027-01-01)

Asked by golem-rack after gfx-fuzz ran its circuit bypassed (gfx-bench before, 48 kHz: transparent,
301 ns / frame bypassed against 282 playing: the analysis ran on, §2.8).
- **The bypass ramp reaches its end.** It was recomputed at each block from what was left, (target −
  g) / 20 ms, so it only approached 0 and the path never rested. It is now linear at one rate (20 ms end
  to end). Polarity and shift ramps keep their old rule (a bypass never waits on them: the wake lands
  them), left for the owner.
- Once faded out, nothing runs but the gestures (learn, clear), the bank's bookkeeping and the main
  grid's window (the mono input through the decimator, stored: no frame, no FFT); no notch. The output is the input bit for bit 20 ms after the switch (`tests::dormant`, blocks 32 –
  128, L = R and L ≠ R, a cut, polarity and shift moved while bypassed). This replaces §2.8's "the
  detector keeps tracking": the policy did nothing with it while bypassed (no trial, set or lift, its
  clock stopped), and the clock still stops where it was. Bypassed 2.8 – 5.3 ns / frame against
  313 – 322 on (test); gfx-bench 3 vs 301 ns at 48 kHz, 7 vs 85 at 192 kHz (the decimator's
  half-bands feed the window).
- **What survives a bypass**: the Fixed bank, every Live and sticky slot with its notch, learn's state
  (`learned_and_live_notches_survive_a_bypass`); clear pressed while bypassed frees every slot
  (`clear_works_while_bypassed`).
- Switched on: the notches land at once on their targets, their filters from rest, polarity and shift
  at once; the main grid's first frame reads the window fed while dormant (its spectra, candidates and
  tracks forgotten), the low grid and the onset readers restart from rest, the policy's clock goes on
  where it stopped; under the 20 ms fade. Held note (110 + 220 Hz, −11 dBFS;
  Fixed 220 Hz −9 dB and 2.5 kHz −12 dB, six Live slots): within 1 dB at once; step 0.0059 (steady
  0.0059); below 20 Hz 0.00031 against 0.00031 for the switch to bypass; peak 0.287 (steady 0.288).
- **A ring after a long bypass** (golem-rack; `a_ring_after_a_long_dormant_bypass`): 10 s bypassed
  over a −30 dBFS pink bed, switched on, a 2.5 kHz ring growing 60 dB / s from −40 (or −20) dBFS, at
  the wake, 50 or 200 ms after: cut by 6 dB after 120 – 185 ms in Speech, 190 – 400 ms in Music, the
  same as a pedal never bypassed within 0.7 ms (bound: one analysis frame, 8 ms). With the window
  restarted from rest, a ring from −20 dBFS at the wake was caught 24 ms late (three frames).
- Arrival: while only silence (peak < −50 dBFS) came in since reset, the bypass switches at once and
  what a patch sets lands at once (the Fixed notches without their glide; 2·10⁻⁵ off the pedal loaded
  with it, the sections' floor history). Golem's arrival (−90 … −60 dBFS floor or DC, the scene, a
  note): bypassed, dormant within the first block; on, worst block ≤ 150 µs at 32 (an analysis frame,
  as in steady play; steady median 3 µs); a −40 dBFS floor is heard: dormant after the fade (21 – 22 ms).
- Goldens: every test and `gfx-bench suppressor` row unchanged (none switches the bypass).

### What golem-rack must do

1. **Catalogue**: block `feedback-suppressor`, category `eq`, name "Anti-Feedback", short "AntiFb", plugin
   "VST3: GoleM FX Anti-Feedback (GoleM)", colour `#ffa091`, roles `["voice"]` (§4.1, names updated).
2. **Presets must not wipe the Fixed bank**: a preset load leaves `fix1_hz` … `fix6_w` alone (the export completes
   every parameter with its default, so as things stand any preset wipes the room). Never put `fixN_*` in a scene.
3. **Pulse `clear` at insert and at patch load**, so sticky slots persisted in a REAPER chunk (`ringout`) from
   another room cannot come back unseen.
4. **The Ring out button**: it latches `learn` (no footswitch by default). golem shows `liveN_hz` / `liveN_cut` /
   `liveN_kind` = 4 as they appear; the user raises the PA until it rings, then stops; golem un-latches `learn`.
5. **Copy the Fixed bank from the meters**: for each slot with `liveN_kind` = 4 (sticky), write the next free Fixed
   notch in the order `fixN_w` ← `liveN_w`, `fixN_hz` ← `liveN_hz`, then `fixN_cut` ← `liveN_cut` last (the cut is
   the commit). The plugin adopts the sticky slot's section when the Fixed notch matches it (±2 % hz, ±1 dB), so
   the hand-over is seamless; the sticky slot then frees itself. No free Fixed notch: the slot stays sticky and
   golem says so. Save the bank with the lane, optionally as a room profile ("ring out again" writes `fixN_cut` = 0
   first).
6. Show `state`, `count`, `gr`; blink on `state` 3; on `state` 5 show **"lower the PA"**.
7. `clear` may be mapped to a footswitch (momentary).
8. Defaults: `vocal-rehearsal` for (feedback-suppressor, voice), `acoustic-fixed-only` for (…, guitar), both
   ring-out only.

### Not done

- Candidate B (dither lock-in); Music Live on voice therefore off by default.
- Rows on real takes (Raph's sung phrases, straight notes, a whistle, acoustic guitar mic and pickup, the mic open
  while the band plays); guitar Live (out of v1).
- The auto gain-trim guard (after v1); a key input (not v1).
- Row 2 in the modal room (ASG 0 for all three policies: the step search ends at the first uncontrolled step,
  to investigate); listening renders (§8.3); CPU above the design's 0.15 – 0.25 µs estimate (≈ 0.8 µs measured on
  a loaded machine, the analysis runs in bypass too).

## Sources

- T. van Waterschoot, M. Moonen, "Fifty years of acoustic feedback control: state of the art and future
  challenges", *Proc. IEEE* 99(2):288 – 327, 2011; KU Leuven ESAT-SISTA TR 08-13:
  https://ftp.esat.kuleuven.be/pub/sista/vanwaterschoot/reports/08-13.pdf (read in full).
- M. R. Schroeder, "Improvement of acoustic-feedback stability by frequency shifting", *JASA* 36(9), 1964
  (via van Waterschoot, not read directly).
- dbx AFS2 Owner's Manual (Harman): https://www.adorama.com/col/productManuals/DBXAFS2.pdf (read).
- Behringer FBQ1000 product page: https://www.behringer.com/en/products/0822-AAE; manual excerpts via
  manualowl.com (search summaries).
- Sabine FBX2410 brochure: https://www.fullcompass.com/common/files/24737-SabineFBX2410Brochure.pdf (search
  summary); FBX-SOLO spec sheet.
- Shure DFR22 brochure / software guide (search summaries): canford.co.uk spec sheet; manualslib DFR11EQ.
- Yamaha DME Designer manual, Feedback Suppressor component (search summary, manualsdir.com).
- Allen & Heath community forum, Qu / SQ feature requests (search summary).
- Waves X-FDBK user guide and maker articles (search summaries): https://www.waves.com/2-ways-to-fight-feedback.
- Alpha Labs De-Feedback: Drew Brashler, "Alpha Labs De-Feedback demo & latency testing", 2026; ProSoundWeb
  (search summaries).
- Sound On Sound, Fishman Aura Spectrum DI review: https://www.soundonsound.com/reviews/fishman-aura-spectrum
  (search summary).
- Boss AD-10 owner's manual (manualslib) and product page https://www.boss.info/global/products/ad-10/
  (search summaries).

## Review (Fable 5.2, 2026-12-25)

**Verdict: build it, in the order the gate gives, and expect v1 to be a voice block whose strong part is the
ring-out.** The survey is right, the architecture (Fixed + Live, time-domain notches, zero latency, the
room in parameters) is the right one, and the designer was honest about the centre of the problem. The
review confirms that the centre is not solved, finds it further from solved than the draft's figures say,
and finds that two of the draft's own rules made it worse. Nothing here needs the design started again.

| Part | Verdict | Rivals (in its use) | Main risk |
|---|---|---|---|
| Ring-out: Learn, the Fixed bank, the room saved by golem | Strong | dbx AFS2's Fixed mode, Waves X-FDBK's Setup, a Boss AD-10's scan; none keeps the room with the patch | golem-rack's side: the copy, and presets that must not wipe the bank |
| Speech (notch at once), `shift` | Good | The class's Speech modes (AFS2, FBQ) | Notches on held tones, by design |
| **Music Live** | **At risk** | Unproven against AFS2's Live in Music mode | Held note vs feedback: 3 trials per second and 22 % of them confirmed on the guitar DI |
| Guitar lanes | Not in v1 beyond the ring-out | A Fishman Aura's three tracking notches do more today | No acoustic take to test on; the draft's analysis grid did not reach the body resonance |

Read: the document, `proto/` (re-run under the 3 GB cap), `docs/golem-contract.md`, `docs/design-review.md`,
`presets/README.md`, the 2026-11-26 reviews, `gfx-dsp/src/{svf,stft,onset,ssb,oversample,grain}.rs`,
`visuals/js/golem-pedals.js`, `visuals/data/{ai,groups,faces,glyphs}.json`, golem's catalogue, and the six
other designs of today for the shared points. Scratch scripts only (hue, oracle, widths, a patched copy of
`sim.py`); `proto/` is unchanged. Tag **[P]** below = measured in this review.

### Measured [P]

| Question | Result |
|---|---|
| Does the prototype reproduce? | Yes: `exp1.py` gives the draft's figures (guitar DI: 36 trials, 7 confirmed, 14 provisional in 12 s) |
| How often does Music cut a guitar that is not feeding back? | 36 trials in 12 s = **3 per second**, each a −6 dB notch for 50 ms, and 14 provisional notches of up to 2.75 s. The draft's own gate allows 0.5 s per minute |
| What are the guitar's false notches? | At least 3 of the 7 are "the peak left the tracker" (post-slope −99): a note that ended. The others logged fell at 0.8 – 1.7 dB / frame: partials that decay or beat |
| With a noise floor at −60 dBFS under every source | Straight voice 5 trials, 0 confirmed; near-pure tones 26 trials, 2 confirmed; guitar 12 trials, **6 confirmed**. Speech policy: 4, 10 and 12 notches. The synthetic sources of the draft sit on digital silence, where the local floor is window leakage |
| How fast does a howl grow? | Flat room, T60 0.5 s: **35, 63 and 163 dB / s** at +2, +3 and +6 dB. The loop's delay that counts is 40 – 55 ms (the group delay at the mode), not the 6 ms direct path |
| So what does a +3 dB howl do under the −6 dB trial? | It falls at about 0.5 dB / frame. The draft confirms at 0.8, and its code **rejects** between −0.8 and −0.3: the notch is released and the band barred for 0.5 s. That is the −32 dBFS of the draft's reaction test |
| At +6 dB | Flat room: never under control in 6 s (peak +3.5 dBFS, last second +0.7 dBFS, at least six notches set). Coloured: −4 dBFS, controlled after 3.5 s |
| What can any detector reach? (oracle: ideal notches placed greedily on the loop response) | Six 60 ¢ notches: **1.6 – 1.7 dB** flat, **4.1 – 4.8 dB** coloured. Twelve 60 ¢: 2.5 – 2.8 and 5.3 – 6.0. Twelve 120 ¢: 2.9 – 3.4 and 6.8 – 7.7. The draft's gate asked 6 dB of Learn in the coloured room with six notches |
| A second step in the trial (release 3 dB, the slope must rise in proportion), with and without a third | **No better**: guitar 13 and 10 confirmed of 38 – 39 trials (8 of 36 before), near-pure tones 5 and 2. In the open loop every confirmation is chance, so this measures the reading: a slope over five frames of a 64 ms window is too noisy to carry thresholds of 0.15 – 0.4 dB / frame on real notes |
| The main grid under 300 Hz | At 100 Hz the local floor has 0 bins and the PNPR neighbours are below bin 0; at 200 Hz, 3 bins |
| Notch width through the bilinear warp | Without the ω₀ / sin ω₀ term: −36 % at 12 kHz / 48 kHz, −42 % at 44.1 kHz, −67 % at 16 kHz / 44.1 kHz. With it: within 0.5 % everywhere |
| Hue `#ff7722` | ΔE\*ab **15** from the drive family's `#e04a00` (the draft: 32, which is its distance from the thrash red) |
| The phase probe of §11 | A −6 dB, 60 ¢ notch offset by 15 ¢ turns the loop by 16°: with τ ≈ 48 ms the howl moves by **0.9 Hz**. A voice drifts by more than that in 50 ms |

### Errors corrected in the body

| # | What | Why |
|---|---|---|
| 1 | §2.4: the collapse rate, and the rule for a slow fall. A howl that responds without falling fast is now **provisional** (held, then the release test), not rejected | "Hundreds of dB / s" used the direct delay. The band between −0.8 and −0.3 dB / frame was a hole exactly where a +3 dB howl lives |
| 2 | §2.4: the trial reads R on the bins at the notch; a peak leaving the tracker confirms nothing | At least three of the seven false notches on the guitar |
| 3 | §2.4: a *loud and steady* suspect takes the ladder; **overrun** added (`state` 5, a −12 dB notch without a trial on a line at full level) | The draft rejected a saturated howl as "flat", and at +6 dB nothing ever told the player to turn down |
| 4 | §2.2: a **low grid** for 60 – 300 Hz; `lowest` 60 – 500 Hz (was 40); thresholds in dB / s | The main grid cannot run the tests under 300 Hz, where the default `lowest` and the acoustic presets pointed |
| 5 | §2.5: the width → Q formula, with the warp term | "The bell's own relation" was not a formula, and the plain one fails the bench's 3 % by a factor of 12 at 12 kHz |
| 6 | §2.6: `shift` on the whole band, no crossover | A split makes a full-depth tremolo at the shift rate around the split frequency |
| 7 | §2.8: no trial, set or lift while bypassed | A trial that cuts nothing reads the source, not the loop |
| 8 | §2.4, §3.3: Learn has the six slots whatever `live_count`; the hand-over to a Fixed notch (state taken over, write order `w`, `hz`, `cut`) | With `live_count` 0 (`acoustic-fixed-only`, "ring-out only") Learn had no slot to write to. Three parameters arrive in up to three blocks |
| 9 | §3.4: 27 meters and 14 + 18 writable, 59 in all | The draft counted 33 and 19 |
| 10 | §2.10: no new gfx-dsp module | `halfband` would be the third half-band of gfx-dsp; `peaks` has one user |
| 11 | §7, §4.1: hue `#ffa091`, rune contrast 8.7 : 1 | Item "Hue" above |
| 12 | §1.1: why AFC is out | The pedal's own output is the reference for its own loop; the routing was not the reason |
| 13 | §1.5, §4.1: expected gain 2 – 6 dB | The oracle |
| 14 | §3.8 and §8.1: the gate, below | — |
| 15 | §5, §6, §9: roles voice, ten presets exported, `acoustic-fixed-only` the guitar default, the AI rules in `rules`' form | The verdict |

Checked and left as written: the survey and its tags (not re-fetched); the feature set of §2.3 (PNPR, the
two growth scales, the comb with its B search, the onset marks: none is proven, all are reasonable and the
gate judges them); lift, round robin and notch hopping; deeper-is-narrower (kept: by ear at coding, and
the ramp moves Q with the depth); 3,072 and 1,536 are on `stft`'s grid, hop N / 8 as gfx-spectralcomp; the
SVF's Bell in f64 at Q 173; `onset::Flux` and `Level` exist with the signatures the design needs; `#[persist]`
has gfx-cab's precedent; `lowest` is gfx-organ's id with another range, which the contract allows; the
contract points (linear ranges, real units, enums at the end, no mode-dependent default, gestures off and
never stored, `setup_only`, 1 / 1 first, latency 0, no key bus); the twelve presets against
`presets/README.md` (lengths, genre ids, one default per instrument, values in range); the ai.json entry's
lengths; the motif, the face and the glyph.

### The discriminators, judged

The one piece of information this pedal has that no listener has is **what the mic does when the pedal
changes its own gain at one frequency**. A source does nothing; a loop answers, by c / τ per dB of cut, and
in a loop that is only near unity too (a held note on a ringing mode loses level under the notch, which is
when the notch is wanted). Every sound-only feature (stability, growth, harmonics) is a filter in front of
that test. So the trial is the right idea; what failed is how it is read and how often it is started.

| Candidate | Judgement |
|---|---|
| **Trial notch, read as a slope** (the body) | Keep as the first thing coded, with the fixes above. Its null is the first thing measured (row 0) |
| **A. Co-partial control** | Try first if row 0 fails: the fall under the trial must be alone. If the other tracks within an octave, or the broadband `Level`, changed slope the same way by more than half as much over the same frames, it was the source. Logic only, no new measurement. It cannot help a lone pure tone |
| **B. Dither lock-in** (input against the pedal's own perturbation) | Try second. Wobble the trial notch by ±2 dB on a fixed pseudo-random sequence of 4-frame chips for about 250 ms, and correlate the slope of R with the sequence. A loop follows the sequence; vibrato, beats and decays do not. The howl stays held the whole time. This is the "input / output correlation" that works: plain correlation of input with output says nothing, since out = notch × in whatever the room does |
| A narrowband probe (a heterodyne at the suspect's frequency, 16 – 32 ms) in place of the STFT bins | The likely cure for the noisy reading. Part of B if B is built |
| Phase probe (an offset notch pulls a howl's frequency) | Not as the test: 0.9 Hz in a 0.5 s room, under a singer's drift. Worth logging beside B as a second sign on steady tones (keys, flute), where a fall has no co-partial to be checked against |
| "Does the growth follow the loop gain" (slope against depth over two or three steps) | The right physics, and it is what the release test already does slowly. As a fast test it failed here [P]: do not build it on STFT slopes |
| Key input with the PA feed (AFC-like) | Not v1 and not needed for the reference (§1.1). Research after v1, as a confirmation at the suspect's frequency only, not as a canceller |
| Key input with a dry DI | No. A vocal mic has none, and an acoustic's piezo is inside the loop with its mic |

Stop rule: the body's trial, then A, then B. If Music still fails rows 0 – 1 on voice, it ships off (§3.8),
and a third candidate needs Raph's word.

### The gate

Tightened, not confirmed. Against the draft:

| Draft | Now | Why |
|---|---|---|
| — | Row 0, the trial's null: ≤ 6 trials per minute, ≤ 1 % confirmed | The draft counted confirmed notches only. The trial rate is the audible cost, and the false-confirm share is what every later number rests on |
| 0 confirmed, no duration given, `sens` 50 | 0 confirmed in 20 min per class, at `sens` 50 and 70, over a noise floor, voices with jitter | Twelve seconds prove no rate; two presets store 65 and 70; digital silence breaks the floor |
| — | Row 1b, bleed | A vocal mic in a rehearsal room hears an organ pad, the steadiest tone there is |
| ASG ≥ 3 / 4 dB (Music), ≥ 5 / 6 dB (Speech), Learn ≥ 6 dB, "stable for 8 s" | Within 1 dB (Speech, Learn) or 2 dB (Music) of the oracle, never negative, MSG read on the frozen notches | The absolute figures are above what six notches can do in those rooms; 8 s passes a slow howl |
| "+20 dB over the noise-driven level", 300 ms | The same, with the level defined (broadband), the +6 dB case added, and a voice source | A candidate needs 15 dB over its neighbours, so the wording decides whether the row can pass at all |
| — | Row 4, a compressor in the loop; row 5, the low grid | golem's voice lane has a compressor after this block; the body resonance is the guitar's whole case |

### Contract, parameters, golem

- **The Fixed bank as parameters, copied by golem from the meters: right, keep.** The contract gives a plugin
  one way out, read-only parameters, and a processor that writes its own writable parameters would be a
  second one that neither host promises to honour. The persisted sticky slots stay as the fallback without
  golem. Two things to settle with golem-rack before integration, neither blocks the coding:
  - a preset load must not touch `fixN_*` (the export completes every parameter with its default, so as
    things stand any preset wipes the room);
  - golem pulses `clear` when it inserts the block or loads a patch, so that sticky slots persisted in a
    REAPER chunk from another room cannot come back unseen. To verify at coding: what a `.vstpreset`
    without the persisted field does to it.
- **27 meters: keep all.** Cheap (they change a few times a minute), and the copy needs each of them.
- `state` grows by one value at the end (5). `gr` and `state` keep their shared meaning.
- No key bus in v1. One can be added later without touching the class id or a parameter id.

### Cross-cutting

- Step clock, step patterns: not concerned.
- gfx-dsp: this design now adds **nothing** to it (the brief's list did not include `halfband` and `peaks`;
  both are withdrawn). No overlap with `stepclock`, `nlfilter`, `vowel`, `loudness`, `matched::design_closed`
  or `body`.
- Hue: `#ffa091` is 34 or more from the 28 hues in place and from today's arp mint, talkbox mint, chartreuse
  and ebony. gfx-talkbox's reviewer is changing that pedal's hue: whoever merges the seven re-runs the
  check, and this pedal falls back to the eq blue if the new one lands within 33.

### Recommendations for Raph

| # | Question | Recommended |
|---|---|---|
| 1 | **Name.** "Suppressor" alone reads as a noise suppressor (a gate) to a guitarist | Display **"GoleM FX Anti-Feedback"**, face "Anti-Fb", catalogue short "AntiFb"; the crate and the block type stay |
| 2 | **v1 scope** | Voice only for Live; ring-out on any lane. Guitar Live after acoustic takes exist and pass |
| 3 | **Default on a sung voice if Music fails its gate** | Ring-out only (Live off), not Speech: Speech notched the straight voice 4 times in 12 s |
| 4 | **`learn` on a footswitch** | No: the "Ring out" button in golem only. `clear` may go on a footswitch |
| 5 | **A guard that turns the lane down** (3 dB steps, back up slowly) when the pedal is in overrun | Not in v1: `state` 5 and a message first. If the flight-case rig is left unattended, it is the one feature that keeps "never a howl that lasts" true, and it is an evening of work after v1 |
| 6 | **Takes to record** before the Music gate can mean anything | Your sung phrase, held straight notes (2 – 4 s, three pitches, soft and loud), a whistle, an acoustic guitar mic'd and by its pickup, and one take of the vocal mic open in the room while the band plays |
| 7 | The draft's questions: ring-out button and room profile; a short howl now and then in exchange for safe held notes | Yes to both: the profile is a room and a placement (§4.2), and Music stays the default |
| 8 | Deeper-is-narrower, or constant width | Keep deeper-is-narrower; decide by ear on the first closed-loop renders |

### What stays open

| Point | Owner |
|---|---|
| **§3.8 rows 0 – 1 on the coded detector**, before anything else of Music; candidates A then B if they fail | golem-fx, first task after the ring-out |
| Whether the comb with B and the onset marks bring the guitar's trials down from 3 per second (unmeasured: the prototype has neither) | golem-fx, row 0 |
| Real voices: the prototype's has no jitter; nobody knows yet how a singer's straight note scores | Raph's takes, then row 1 |
| The preset exception for `fixN_*`, the `clear` at insert, the "Ring out" flow, `state` 5's message, the block type `feedback-suppressor` in category `eq` | golem-rack |
| The seven hues checked together | Whoever merges today's designs |
| A real room: the flight-case golem, ring out, one song at the last stable gain + 3 dB (§8.3) | Raph |
| AFC-like confirmation from the PA feed; the guard | After v1 |
