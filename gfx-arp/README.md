# gfx-arp

> **Status: CODED v0.1.0, 2026-12-25** (Claude Opus 5.5), from the design below (designed and reviewed 2026-12-25:
> Claude Opus 5.5, Claude Fable 5.2, the Review at the end, whose decisions are applied). Displayed **"GoleM FX Arp"**,
> new golem block **`arpeggiator`** (category `pitch`, proposed in §5.1), VST3 class id `GoleMFxArpeggi01`.
> Measured on the Rust code (details in **As coded**):
> - **G2**: gfx-dsp `stepclock` written to §11's API; gfx-killswitch moved onto it renders **bit-identically** (hash of
>   26 presets × 44.1 – 192 kHz × mono / stereo × playing / stopped, taken before the move); host grid ±1 sample
>   over 64 bars.
> - **G1** pass: untied step changes −93.3 dB (`length` 75 %) / −79.2 dB (100 %), ties −59.9 dB (after the named
>   fallback: a 1 ms dip on shifted ↔ shifted ties), pitch ≤ 0.23 ¢ from 5 ms; unison ↔ shifted ties on `lead-clean`
>   66 / 67 within ±4 dB of their neighbours.
> - **G5 fails** after its fallback (`CenteredShifter::retrigger()`): envelope correlation 0.33 at worst (≥ 0.9
>   asked). v1 ships **`artic` = Sustain only**; Re-pick is appended later (§3.9's rule).
> - **G6** partial: Poly targets −1.25 / −1.32 dB mean at 120 / 180 BPM (≥ −3 asked), bursts ≤ −61.8 dB; the
>   previous step's partials −11.7 dB at worst (≤ −30 asked), mostly the phase vocoder's own stationary floor.
> - **gfx-bench** `check` 32 / 32 at 44.1 – 192 kHz; latency 0 measured = 0 reported. **CPU** 0.55 µs / sample mono,
>   1.14 µs stereo at 48 kHz (defaults: Mono, Pick); ≈ 0.75 with Scale, ≈ 1.0 with Poly + Scale.
> - **Presets** (15) levelled on golem's clean and funk DIs: means −1.4 … −0.0 dB re bypass. G3, G4 and the
>   listening renders are not run yet (no annotated takes): see As coded.

golem's **pitch sequencer / arpeggiator**. Each note you play becomes a tempo-synced pattern of pitch-shifted
steps: hold one note and it plays root, third, fifth, octave in sixteenths, in the song's key, restarting on
every pick or locked to the backing track's grid. It is the guitarist's arpeggiator: no MIDI, no hex pickup,
played from the DI. Its audience: guitar first (synth-pop and trance arpeggios, prog and math-rock cascades,
ambient harp-like runs, pedal-tone shred figures), bass (octave pulses, disco octaves), keys and voice as
textures.

**The sound.** A clean, in-tune step pattern that follows the note you play: in Scale mode a C plays C-E-G-C and
a D plays D-F-A-D in C major (the patterns are diatonic, like a keyboard arpeggiator holding a chord of the key).
Steps can be gated (staccato), tied (legato) or glided (slides). With **Re-pick** each step replays the pick's
attack, so the arpeggio sounds plucked (a harp, a marimba) rather than a sustained note stepping in pitch.

| Pedal | What it does with pitch | Rhythm | Key-aware | Latency |
|---|---|---|---|---|
| gfx-pitch | one or two fixed voices, EXP whammy, triggered bend | none | yes (harmony) | 12 ms (Whammy) / 6.6 – 10 ms (Poly), reported |
| gfx-killswitch | none | 16-step gate patterns, swing, pick restart | — | 0 |
| gfx-glitch | spectral holds / scatter | LFO / envelope | no | dry 0, wet 53 ms |
| **gfx-arp** | **a 16-step sequence of intervals applied to the note played** | **gates, ties, glide, swing, directions, repeats; Pick / Beat / Note / Pick on Beat** | **yes (Scale mode, song key)** | **0 reported by default** (shifted steps lag by the engine's 12 ms; `align` reports it instead, §3.6) |

## 1. State of the art

Survey of 2026-12-25. Tags as the other designs: **[M]** manufacturer page or manual · **[V]** read in a manual,
paper or source code (cited) · **[F]** review or forum post · **[I]** inference · **[U]** claimed, not verified.
Brand names are sound references only; none appears in a parameter, a pattern or a preset name.

### 1.1 Hardware and modellers

| Reference | What it does | Limits we read | What we take |
|---|---|---|---|
| **Fractal Axe-Fx III, Pitch block type "Arpeggiator"** ([Blocks Guide](https://www.fractalaudio.com/downloads/manuals/fas-guides/Fractal-Audio-Blocks-Guide.pdf), p. 81) [V] | "Uses a 16-step sequencer to control the shift amount of a harmonizer"; "intelligent" within a key / scale: "the note C natural will arpeggiate as C-E-G (C major), but the note D natural will arpeggiate as D-F-A (D minor)". Parameters: Key, Scale, **Arpeggiator Run** (on = runs, off = stops and resets), **Trigger Thresh** ("the sequence starts automatically when you play above this level and resets when you stop, so each new phrase starts from Step 1"), Steps, **Repeats** (count or Infinite), Tempo (a rhythmic value), **Amplitude Shape, Pan Shape** + Alpha, **Step 1 … 16 Shift** in scale degrees (±24). One voice, no delay, no feedback (type table) [V]. A "Chromatic" scale makes it a fixed-semitone pattern [V] | Restart by level threshold, not by pick; no per-step gate, tie or glide in the guide; users ask for Pause / Step controls ([forum](https://forum.fractalaudio.com/goto/post?id=2439141)) [F] | **The closest rival and our baseline**: 16 steps, key / scale, repeats, amplitude and pan per step. We add a pick restart, gates / ties / glide, swing, directions, Re-pick, the song key from golem |
| **Eventide H9 / PitchFactor "HarPeggiator"** ([H9 Algorithm Guide](https://www.bax-shop.nl/downloads/products/9000-0009-0989/eventide_h9_algorithm_guide.pdf), pp. 13 – 18) [V] | "Dual 16-step arpeggios" combining a 16-step pitch-shift sequencer, a 16-step rhythm sequencer and a 16-step effect sequencer (filter, fuzz, glitch). **Pitch: 26 preset sequences + Random**, each step a chromatic interval (octaves, fifths, fourths, thirds…); several sequences **glide within a step**. Rhythm: 20 presets + Random, level per step; **Dynamics** = attack / release of each step ("at minimum the audio takes the entire step length to fade in… at maximum present for only 1/10 of the step"); Step Length in ms or a note value; Performance switch = **Restart** [V] | **Preset sequences only**: no user editing ("you're limited to the patterns that the programmers found useful", [forum](https://www.eventideaudio.com/?p=174420)) [F]. Chromatic intervals: the guide's tables are fixed intervals, not key-aware [V] | Separate pitch and rhythm layers (our step values and gate / tie / accent masks); a step's own attack / release (`length`, `edge`); a restart switch; glide inside a pattern (our Swoop) |
| **Meris Hedra** ([Hedra500 manual](https://www.meris.us/wp-content/uploads/2020/01/Meris_Hedra500_Full.pdf); [SOS](https://www.soundonsound.com/reviews/meris-hedra)) [M] | Three pitch voices ±2 octaves, each with a tempo-divided delay: rhythmic patterns by delay, not by step. Key knob (diatonic, maximum = chromatic), scales: Major, Minor, Melodic Minor, Harmonic Minor, Double Harmonic, Lydian Pentatonic, Minor Pentatonic; **pitch correction** None / Loose / Strict / glide [M] | Three voices only, the pattern is delay taps [I] | Key-aware intervals are expected in this class; a delay-based arpeggio stays gfx-delay's job (gfx-arp + gfx-delay is the pairing) |
| **Hologram Microcosm, Glitch bank "Arp"** ([manual](https://cdn.shopify.com/s/files/1/0920/2928/8752/files/MC_manual_WEB.pdf)) [M] | "Sequences samples of recent note onsets into arpeggios"; Activity = the number of steps; variation B "includes various playback speeds resulting in a pitch-shifted pattern", C a random filter per sample [M] | Pattern not editable, pitch by playback speed [I] | **Replaying the onset per step** = our Re-pick articulation (§3.4) |
| **Meris Enzo, "Arp" synth mode** ([Enzo manual](https://www.analoguehaven.com/meris/enzo/manual.pdf)) [M] | "Turns your chords into sequenced patterns linked to the tap tempo"; Poly and Arp modes "designed for tracking full chords" (Enzo X manual) [M]. A user calls it "almost impossible to use" (Thomann review) [F/U] | A tracking synth, not a shifter of the guitar's sound [I] | The "chord in, notes out" arpeggio is the real wish; it needs chord transcription (§3.8: phase 2, not v1) |
| Red Panda Particle 2 ([SOS](https://www.soundonsound.com/reviews/red-panda-particle-2)) [M] | Granular delay with pitch modes Detune / Density / LFO; no step sequencer [M] | — | Nothing to take for steps |
| DigiTech Whammy, Boss PS-6, EHX Pitch Fork (gfx-pitch §1, §2.1) [V] | Fixed or treadle / switch-driven shifts; no sequencer | — | gfx-pitch already covers them |
| Line 6 Helix / HX [I] | No arpeggiator in the pitch blocks found in this survey [U] | — | A gap in the modeller class besides Fractal |

### 1.2 Plugins

| Reference | What it does | What we take |
|---|---|---|
| **Eventide Quadravox** ([user guide](https://downloads.eventide.com/audio/manuals/plug-ins/Quadravox+User+Guide.pdf)) [M] | Four diatonic pitch + delay voices on a "Notation Grid" for harmonies or "complex rhythmic sequences"; up to 2 octaves in diatonic steps [M] | A grid editor is how plugins show this; golem's Designer needs one (§5.3) |
| Urban Kits **Plural** ([BPB, 2026-04](https://bedroomproducersblog.com/2026/04/02/urban-kits-plural/)) [F] | Free pitch-shifting sequencer, up to 16 steps, ±1 octave per step [F] | 16 steps is the norm |
| Woodman's **WoodStepper** ([KVR](https://www.kvraudio.com/product/woodstepper-by-woodmans-immaculate-maple-syrup-studio)) [F] | Audio step sequencer, pitch shifter per step with a glide control [F] | Per-step glide is expected |
| HZE **StepShifter** ([KVR](https://www.kvraudio.com/product/stepshifter-by-hze)) [F] | Steps switch between −12 / 0 / +12 by varispeed (half / double speed) [F] | Varispeed changes duration: not for a live rack |
| Sugar Bytes Thesys [F] | MIDI sequencer: pitch row ±12 st, chromatic or scaled [F] | Chromatic / scaled as one switch (our `harmony`) |
| Ableton Arpeggiator, keyboard arpeggiators [I] | MIDI: Up, Down, Up-Down, Converge, Random, gate, swing, retrigger on note / beat, repeats | The direction and retrigger vocabulary |

No plugin found that tracks a guitar's note **and** sequences key-aware intervals **and** restarts on the pick,
at zero reported latency. Fractal's block is the only one that does the first two [V].

### 1.3 Methods

- **Delay-line shifting with splice search** (WSOLA, Verhelst & Roelands 1993; the H3000's "deglitch"): per-sample
  ratio, so a step change is an instant ratio change with no waveform discontinuity; gfx-pitch measured it in
  tune within 0.07 ¢ at every integer shift −24 … +24 on 82 – 880 Hz (gfx-pitch status) [V].
- **Peak-locked phase vocoder on asymmetric windows** (Laroche & Dolson 1999; Mauler & Martin 2007), gfx-dsp
  `pv_shift`: chords, 6.6 / 10 ms; the previous chord sits −17 to −24 dB down 40 – 120 ms after a change (gfx-pitch
  status) [V]: the number that decides how fast Poly can step.
- **Note tracking**: YIN (de Cheveigné & Kawahara 2002), gfx-dsp `detect` (~12 kHz, ~2.7 ms hop, confirming note
  tracker; 97 % pitch-class agreement on the lead DIs, gfx-pitch) [V].
- **Onsets**: Bello et al. 2005 (detection function + peak picking), gfx-dsp `onset::Pick` (killswitch: one restart
  per pick, ≤ 2 ms) and `onset::PitchJump` (legato note changes) [V].
- **Step clock**: gfx-killswitch's coded clock: phase from the host position per sample (f64), swing pairs
  (1 ± s)·T, offset, raised-cosine edges clamped to 45 % of a segment, settings latched at step boundaries [V].

### 1.4 What players love and hate [F/I]

- Love: an arpeggio "for free" from one note; key-aware patterns (Fractal users post arpeggio presets per key).
- Hate: patterns that cannot be edited (H9) [F]; restart by level threshold that misfires on soft notes or keeps
  running through a fast line [I]; arpeggios drifting off the backing track (no host sync) [I]; the sustained
  note "stepping" sounds like a synth, not a guitar: hence Re-pick [I]; latency in the dry path (a 12 ms lane
  hurts a tight player) [I]: hence zero reported latency by default.

## 2. Decisions in one table

| Question | Decision | Why |
|---|---|---|
| Engine for single notes | gfx-dsp `CenteredShifter` (gfx-pitch's Whammy engine), centre 12 ms (Guitar range) / 24 ms (Bass range) | Coded, measured, per-sample ratio: a step change is clean |
| Chords | **Poly engine**: gfx-dsp `PvShifter`, Stable mode (10 ms). **Each step transposes the whole chord** ("chord steps"). True chord → arpeggio (notes of the chord one by one) is **phase 2** (§3.8) | The vocoder works on chords; isolating a chord's notes needs transcription with 100 – 400 ms lags |
| Latency | **0 reported** by default: the dry is live, unison steps play the live input, shifted steps play the shifter's output, which lags by its centre (12 ms). `align` (setup only) reports the engine's latency and delays the dry, as gfx-pitch does | The wet is a rhythmic voice whose gates sit on the grid at the output; a 12 ms lag of its content is inaudible as rhythm, while 12 ms on the whole lane is felt (§3.6) |
| Interval unit | **Semitones**, and in Scale mode the gfx-pitch harmony law: a nominal interval becomes the scale step it names (+3 / +4 a third, +7 a fifth, +12 an octave), with gfx-dsp `harmony_interval` unchanged | One meaning for the same knob in gfx-pitch and gfx-arp; octaves stay octaves in every scale size (pentatonic included), which Fractal's degree count does not give |
| Patterns | `figure` enum: 13 built-in patterns that own their steps, gates, ties and count, plus **Custom** (the 16 step parameters) | Usable face without a grid widget; the AI and presets pick patterns by name; organ's register / Custom rule |
| Steps as parameters | `s1` … `s16` IntParams (−24 … +24 st); `pattern` (firing mask, killswitch's id and form), `ties`, `accent` 16-bit masks; `steps` 1 – 16 | golem's Designer edits them as stepped knobs today; a step-grid widget is proposed (§5.3) |
| Articulation | `artic` Sustain · Re-pick | Re-pick replays the note's attack per step (§3.4) |
| Restart | `trigger` Engage · Pick · Beat (killswitch's options, same order) + Note · Pick on Beat | Pick restart is the guitar default; Pick on Beat keeps the grid |
| Stereo | 1 / 1 first; 2 / 2 second with `pan` (alternate steps left / right) | Not stereo by nature (contract) |

## 3. Algorithm

### 3.1 Signal flow (per channel; the clock, detectors and pattern are shared)

```
x ─┬───────────────────────────────────────────────────────────────► dry (live; delayed by λ only when align)
   ├─► onset::Pick / PitchJump ─► restart ─┐
   ├─► YIN + NoteTracker (Scale, Note) ─► pc┤
   │                                         ▼
   │                         step clock (transport / free, swing, offset, order, repeats)
   │                                         │ step k: interval i_k, gate, tie, accent, pan
   ├─► history line (4 s) ── Re-pick tap D_k ┤
   │            │                            ▼
   │            └─► src ─► shifter (Mono: CenteredShifter · Poly: PvShifter) at 2^((i_k+shift)/12)
   │                 └──────────────► unison path (src, no shifter) on every step at exactly 0 st
   │                                         ▼
   └──────────────────────────────── wet = path × gate env × accent × pan ─► equal-power mix ─► level
```

- `src` = the live input in Sustain, the Re-pick tap in Re-pick (§3.4).
- **Shifter vs unison path** (review: the draft sent a whole tied run through the shifter, which combs its unison
  steps against the live dry). A step whose interval is exactly 0 st **always** plays `src` directly (the unison
  path: no shifter, zero lag, bit-exact). A step with a non-zero interval plays the shifter.
  - The shifter runs on `src` at all times. While the unison path sounds, its ratio already sits on the interval the
    next shifted step **starts from** (its target, or 0 st when a glide leads into it), set when the unison step
    starts (Random and Walk draw one step ahead), so it is settled when its turn comes.
  - The path changes at the bottom of the gate dip on untied steps (§3.3), and inside an open gate on ties by a
    **6 ms crossfade** centred on the boundary (after the glide has landed, when a glide ends on 0 st): equal-power
    when the two sides differ in pitch, equal-gain when both are at unison (the shifter at ratio 1 is a 6 – 18 ms-old
    copy of `src`, correlated with it: a partial dip during those 6 ms at worst, never a comb that lasts the step).
  - `CenteredShifter::set_recentre` stays **off** here (gfx-pitch turns it on): the unison path already gives the
    exact unison, and re-centring would detune the shifter by up to 7 ¢ for up to 1.6 s after each shifted step
    (gfx-pitch's measurement), longer than any step.

### 3.2 The step clock (gfx-dsp `stepclock`, extracted from gfx-killswitch; API in §11)

- **Sync** (`sync`, the contract's list, Off = free at `rate` steps / s, 1 – 30 Hz). Step length T = note value
  at the host tempo (no tempo → 120 BPM).
- **Phase source by `trigger`**:
  - Engage: free accumulator restarted when the block turns on (bypass edge) or `restart` rises. (Both restart the
    free accumulator in every trigger mode, as gfx-killswitch does; with Beat and the transport playing the grid wins.)
  - Pick: restarted at each pick. The detector is gfx-dsp `onset::Pick` (gfx-swell's: the 1.5 kHz high-passed
    0.2 / 5 ms envelope against its 150 ms average, **plus the slope test** that keeps a low note's per-period ripple
    from firing), with gfx-killswitch's `sens` mapping: rise R = 12 − 10·s dB, floor = −30 − 30·s dBFS on the
    envelope (s = `sens` / 100), refractory 40 ms, `slope_ms` 3, `hold_ms` 13.4 (Guitar) / 26.8 (Bass: one period of
    the lowest note). gfx-killswitch itself still carries an inline copy of the envelope without the slope test; it
    keeps it (its renders must not move).
  - Beat: phase from `pos_beats` per sample, anchored on beat 0 (4/4, killswitch's choice); transport stopped →
    Engage.
  - Note: Pick, plus a restart on each new note without a pick (`onset::PitchJump::feed` on this pedal's own YIN
    readings: hammer-ons, pull-offs, legato; glides drag the reference so a bend does not restart). A jump is
    confirmed 15 – 40 ms after the change (the YIN window, then a stable pair): the clock restarts at the
    confirmation, not back-dated; Re-pick's t₀ is back-dated by `Jump::lag`. **Same-note hold-off**: a jump whose
    back-dated time falls within 60 ms after a pick restart is that pick's own note and is ignored (without it every
    picked note would restart twice: the pick, then its pitch).
  - Pick on Beat: with the transport playing, a pick resets the step **index** to step 1 immediately; the step
    boundaries stay on the grid. If the next grid line is less than ½ T away, step 1 lasts through the following
    line (no sliver steps). Transport stopped → Pick.
- **Swing** (`swing` 0 – 75 %): pairs last (1 + s)·T and (1 − s)·T. **Offset** is not exposed (killswitch's id
  kept free for later).
- **Order** (`order`): Forward · Reverse · Ping-pong (ends once: 1 2 3 4 3 2) · Random (uniform, never the same step
  twice in a row when steps ≥ 3) · Pendulum (ends twice: 1 2 3 4 4 3 2 1) · Walk (±1 step, random). The first four are
  gfx-seqfilter's `order`, in its order; Pendulum and Walk are appended here.
  Random draws from a xorshift seeded at `reset` (contract: deterministic); a restart does not reseed.
- **Repeats** (`repeats` 0 – 16, 0 = loop): after N passes of the pattern the wet gate stays closed until the next
  restart (Fractal's Repeats). A one-shot flourish per pick = `repeats` 1. A pass = `steps` steps (2·`steps` − 2 in
  Ping-pong, 2·`steps` in Pendulum). With `trigger` Beat and the transport playing there is no restart to count
  from: `repeats` is ignored (loop).
- **Latching**: `figure`, step values, masks, `steps`, `order` are read at each step boundary (killswitch's rule:
  a change mid-step would cut the step). `length`, `mix`, `level`, `shift` act continuously.
- **Hold** (`hold`, gesture): while on, the sounding step is frozen: its gate opens fully and its interval holds (a
  fermata; a running glide finishes). **The clock runs on underneath** (gfx-seqfilter's `hold`, same meaning); on
  release the pattern rejoins the clock at the next step boundary, so it stays in time in every trigger mode. Picks
  during a hold restart the clock but not the frozen step.

### 3.3 Gate, accent, glide

- **Gate envelope** of a step of length L (after swing), t counted from its boundary, open length O = `length` × L:
  rise rc(t / e) over [0, e], 1 until O − e, fall over [O − e, O], 0 after; rc(x) = ½ − ½ cos πx (killswitch's),
  e = min(`edge`, 0.45·O) (`edge` 0.5 – 20 ms), so a step always reaches full level and full silence. A step whose
  `pattern` bit is clear is closed for its whole length (a rest). At `length` 100 % an untied step therefore dips
  over 2 × e around its boundary and **the interval changes at the bottom of the dip** (gain exactly 0 at that
  sample; the shifter's ratio and the path switch there). Unlike gfx-killswitch (whose opening edge *ends* on the
  boundary), the step *starts* opening on the boundary: the replayed or shifted attack must not be heard before it.
  A tied step ignores `length` (it holds to its boundary); `length` shapes the last step of a tied run. A tie into
  a rest is ignored (the step closes as an untied one).
- **Tie** (`ties` bit k): step k's gate stays open into step k + 1 (no dip, no re-trigger in Re-pick); the pitch
  moves at the boundary, by glide if `glide` > 0, else **instantly** (an instant ratio change of the delay-line
  shifter has no waveform jump: the read position is continuous, only its speed steps; the running grains are ended
  early by `CenteredShifter`'s compressed-fade guard, in 1 – 2 ms at the worst jump, −24 → +24 st, where the heads
  sit 6 ms or more from the line's edge and close on it at 3 samples per sample: gate G1). Bit k
  sits on the **outgoing** step (step k → the step played next, whatever the `order`), as a tie in notation and the
  303's slide flag.
- **Glide** (`glide` 0 – 500 ms): the interval moves linearly in semitones over min(`glide`, the step) at every
  pitch change while the gate is open, i.e. on ties and at `length` 100 %; a closed gate hides it. The Swoop pattern
  owns a glide of half a step on its ties (the slide is the pattern; with a whole step, as first drafted, the pitch
  would only reach the fifth and the octave at the instant it leaves them); `glide` acts on top as
  max(`glide`, pattern glide). **Step changes are not slew-limited** (review: the draft said both "instantly" and
  "1 st / ms"; a 48 st step would chirp for 48 ms, most of a 1/32 step): gfx-pitch's 10 ms one-pole + 1 st / ms slew
  applies to `shift` only, the EXP whammy on top. If G1 fails, step changes on ties take a 4 st / ms slew (12 ms for
  48 st), then, if that fails too, a forced 2 × 1 ms dip.
- **Accent** (`accent` bit k, Custom only): an accented step plays at 0 dB, the others at −`accent_depth` dB (0 – 12 dB,
  default 0 = no accents heard). An empty mask (0) means no accents: every step at 0 dB (gfx-killswitch's rule),
  not every step attenuated. The thirteen built-in figures own no accents in v1.
- **Pan** (2 / 2 only): odd steps at −`pan`, even at +`pan` (equal-power law, 0 – 100 %); mono layout ignores it.

### 3.4 Re-pick: each step replays the attack

The history line keeps the input (`src` before the shifter) for 4 s. At a restart (pick, note) at time t₀ the
clock stores t₀ − 2 ms (the Pick detector fires ≤ 2 ms after the true onset, killswitch bench). At the start of each
**untied** step k at time t:

- D_k = (t − t₀ + 2 ms) − λ if the run is shifted (λ = the shifter's centre: its content lag is subtracted, so the
  replayed attack arrives on the step boundary), D_k = t − t₀ + 2 ms if it is unison; D_k ≥ 0 (step 1 at the pick
  itself: D = 0, the live input).
- The tap reads at delay D_k, fixed for the step: the replay runs at 1×, so it is always causal; the shifter
  sets the pitch.
- **When the tap changes** (review: at the dip's bottom the shifted attack would come out λ late and the formula
  above would be wrong). Unison step: at the boundary (the dip's bottom), a 2-tap crossfade over e. Shifted step:
  the shifter's *input* tap changes λ **before** the boundary, so that the attack leaves the shifter on the
  boundary; this is possible whenever the shifter is not sounding over those λ ms, i.e. the previous step plays the
  unison path or its gate has closed by then ((1 − `length`)·L ≥ λ + e: 12 ms + e on Guitar, 24 ms + e on Bass).
  Otherwise (long `length` at fast rates) the tap changes at the dip's bottom and that step's attack trails by up
  to λ: named, and measured by G5.
- The attack passes through a two-head splice shifter: it is the shifter's attack (two heads may each replay it a few
  ms apart at large intervals), as any picked note through gfx-pitch's Whammy. G5 measures it on the envelope; if
  it fails, the fallback is a new `CenteredShifter::retrigger()` that starts one head at full weight on the attack
  (behaviour-neutral for the other users of the shifter).
- If D_k would exceed 4 s (a note ringing longer than 4 s without a new pick), the step plays the live input
  (Sustain) until the next restart.
- Tied steps keep their tap (a tie is legato in both articulations).

**Re-pick needs a restart source**: with `trigger` Beat or Engage, t₀ is the last pick heard by the Pick detector
(it runs in every mode while Re-pick is on), so Beat + Re-pick replays the last pick on every grid step.

**Re-pick with Poly**: not in v1. The vocoder's 8,192-sample analysis (170 ms at 48 kHz) would carry the previous
tap's content across a jump (an *input* change, the −17 to −24 dB residue gfx-pitch measured); Poly forces Sustain
(`artic` greyed by `depends`). Confirmed by the review: no bench try in v1.

### 3.5 Intervals, Scale mode, chords

- Step interval s_k (st) from the pattern (Custom: `s<k>`).
- `harmony` Off: interval = s_k + `shift`.
- `harmony` Scale: interval = `harmony_interval(pc, key, scale, s_k)` + `shift`, where pc is the NoteTracker's held
  pitch class (gfx-pitch exactly: YIN on the undelayed input, two agreeing analyses, ±0.4 st of a note, unvoiced
  frames hold; no note yet → pc = key). `shift` stays chromatic (gfx-pitch's bend rule), smoothed and slew-limited.
- **Timing of the decision** (corrected by the review: the draft counted "2 – 3 hops = 5 – 8 ms"). The interval of
  step k is computed at its start from the current pc. YIN compares its last 13.3 ms (Guitar; 26.3 ms on Bass, floor
  38 Hz) with the same span one period earlier, so a new note reads clean 13.3 ms + one period after its onset, and
  the tracker wants two agreeing analyses 2.7 ms apart: a new pc is confirmed **18 – 30 ms after the pick** on Guitar
  (35 – 55 ms on Bass), i.e. 6 – 18 ms into the shifter's content (λ = 12 ms).
  - Every built-in figure but Cascade starts on 0 or +12 st, which no pc changes, and its first pc-dependent step
    comes one step later (≥ 31 ms at 1/32 and 240 BPM): in tune from its first sample on Guitar.
  - A figure whose **first** step depends on the pc (Cascade's +19 on the scale's 7th degree; a Custom pattern
    starting on a third) starts from the previous note's pc and re-targets when the new one is confirmed: a 1 st
    correction through a 1 st / ms slew, heard as a short scoop in the attack when the two notes' intervals differ.
    Accepted and measured (G4); gfx-pitch's harmony does the same.
  - A pc change during a step re-targets the interval at once (1 st / ms), only while that step is shifted and untied
    (a tie keeps its interval: a slide must not jump).
  - **Nominal semitones → scale steps** (gfx-dsp `harmony_interval`: round(s × notes / 12)), 7-note scales: ±1, ±2 a
    second · 3, 4 a third · 5 a fourth · 6, 7 a fifth · 8, 9 a sixth · 10, 11 a seventh · 12 an octave · 14 a ninth ·
    16 a tenth · 19 an octave and a fifth · 24 two octaves. Several values name the same step: in Scale mode
    golem's step grid should label a column by its step name (3rd, 5th…), not its semitones (§5.3).
- **Range**: the total is folded by octaves into −24 … +24 st (the shifters' ratio limits 0.25 – 4).
- **Chords (Poly)**: the whole chord moves by the step's interval. In Scale mode a chord gives no stable note: pc
  is fixed to the key (the pattern's intervals are the scale's own intervals from the tonic: a "parallel
  diatonic" fallback, in key for chords built on the tonic, not for others). Documented on the face's help and in
  the AI guide.
- **How fast Poly steps** (corrected by the review). The −17 to −24 dB residue 40 – 120 ms after a change that
  gfx-pitch measured is about a change of the **input** chord inside the 170 ms analysis window; it limits how fast
  the *player* may change chords (as in gfx-pitch), not the step rate. A step is a change of **ratio** on an
  unchanged input: `PvShifter` takes it at the next frame (hop 5 ms at 48 kHz) and the new frame fades in over the
  synthesis window's half (5 ms), so the old pitch is gone 5 – 10 ms after the step. Consequences: (i) no rate limit
  is recommended beyond G6's result; (ii) the ratio is written **7.5 ms before** each boundary the clock can foresee
  (1.5 hops; every boundary except a pick restart), so the change straddles the gate dip; (iii) in Poly `edge` acts
  as max(`edge`, 5 ms); (iv) after a pick restart the first shifted step may sound its old interval for up to 10 ms.
  Unison steps play the unison path, as in Mono [bench G6].

### 3.6 Latency (fixed, reported or not, justified)

A shifter cannot shift with zero delay: the splice shifter needs half a grain of room plus the splice search;
gfx-pitch's 12 ms centre for single notes is the measured whammy-grade compromise (search over half a low-E period).
The arpeggiator's output, however, is a rhythmic voice: its steps open and close **at the output time, on the grid**;
only the content inside a shifted step is 12 ms old. So:

- **`align` off (default)**: reported latency **0**. Dry live. Unison steps play the live input (no shifter: zero lag,
  bit-exact), in tied runs too (§3.1). Shifted steps play the shifter's output: content 12 ms (Guitar) / 24 ms (Bass) /
  10 ms (Poly) behind; Re-pick subtracts the lag from its tap when it can (§3.4). What is late, named: (i) the
  **pick attack of a figure that starts on a shifted step** (Down, Cascade, a Custom pattern): at `mix` 100 % the
  note's first transient is heard λ late, at lower `mix` it follows the dry attack by λ (a 12 ms flam of two
  different pitches, at the fusion limit); the eleven other figures start on the live note; (ii) on a tie between a
  unison and a shifted step, the 6 ms path crossfade of §3.1.
- **`align` on** (setup only, structural, never in a scene): reported latency = the engine's (Guitar 12 ms, Bass
  24 ms, Poly 10 ms; samples rounded at each rate as gfx-pitch's `latency_of`), the dry **and the unison path** are
  delayed by it, so every step, shifted or not, is λ late and the host compensates; changes only with `engine`,
  `range` or `align`, never with a step. For recorded takes; live, 0 is the right report (reporting does not make
  the player hear himself sooner, it only delays the other lanes).
- **Why this is within the contract** ("zero latency, unless reported"): the pedal's dry path and its step gates are
  at zero delay; the lag is inside the wet's content, as a chorus's or gfx-glitch's wet (dry 0, wet 53 ms, reported
  0). gfx-pitch reports because its wet is the instrument itself at every instant (a whammy at `mix` 100 %, a
  harmony that must sit on the dry); here the wet is a gated voice whose rhythm is made by the gates.
- **Unison coherence law.** On an untied unison step the wet is the same signal as the dry, so an equal-power mix
  would sum coherently (+3 dB at 50 %). The wet gain on such steps is g_u = tan(θ / 2) instead of sin θ
  (θ = `mix` · π / 2), so cos θ + g_u sin θ = 1: unison and shifted steps play at the same loudness (shifted wet is
  uncorrelated with the dry: cos² + sin² = 1). At `mix` 100 %, g_u = 1. Each path carries its own gain (g_u on the unison path, sin θ on the
  shifter), so the law follows the path through the gate dip and through a tie's crossfade.

### 3.7 Rates, stereo, bypass, CPU

- **Sample rates 44.1 – 192 kHz**: every time constant in ms; YIN decimated to ~12 kHz; `PvShifter::modes` scales
  with the rate (8,192 at 48 kHz, next power of two at others); the history line is 4 s × rate (192 kHz stereo:
  6.1 MB, allocated in `prepare`). No oversampling (no nonlinearity).
- **Stereo 2 / 2**: one clock, one detector (on the L + R sum), one shifter per channel; `pan` as §3.3.
- **Bypass** (`bypass`, `make_bypass`): 10 ms equal-power crossfade to the dry (the delayed dry in `align`); no trails
  (the step pattern stops). Engaging restarts the free clock (every trigger mode; gfx-killswitch's rule).
- **Smoothing**: `mix`, `level`, `length`, `shift`, `glide`, `rate` through gfx-dsp `exp_smooth` (the contract's EXP
  rule); `shift` then gfx-pitch's 10 ms one-pole + 1 st / ms slew.
- **CPU** (48 kHz, mono) [I, from gfx-bench figures of the reused parts]: Mono engine 0.5 – 0.7 µs / sample
  (gfx-pitch at defaults 0.64 µs, same shifter); YIN +0.06 – 0.08 µs (Scale or Note only); Pick detector, clock,
  history and taps < 0.05 µs. Poly engine 0.15 – 0.8 µs (gfx-pitch: six-note chord to white noise). Worst case
  ≈ 0.9 µs mono, × 2 in stereo: **medium**, well under the 5 µs pedal budget.
- **Real time**: everything allocated in `prepare` (both engines planned, as gfx-pitch); nothing blocks on enable.

### 3.8 What v1 does not do (named)

- **Chord → arpeggio** (play a chord, hear its notes one after another). Needs the chord's notes isolated: gfx-dsp
  `multipitch` names them (confirmed after up to 0.4 s) and the `spectral` core (gfx-organ, gfx-polysynth) could gate
  the bands of one note's harmonic comb per step, with the organ's 100 – 170 ms bloom. A research item for phase 2,
  appended as a new `engine` option (enums grow at the end).
- Per-step filter / fuzz / glitch (the H9's effect sequencer): chain gfx-arp → the filter-sequencer pedal or gfx-glitch.
- Formant preservation on voice (gfx-golem / gfx-formant territory).
- MIDI clock or MIDI note input: golem gives tempo through the host transport.

### 3.9 Hard problems and the gates that must pass before the rest is coded

| # | Problem | Gate (gfx-bench, before the plugin) |
|---|---|---|
| **G1** | Step changes on a sustained note through `CenteredShifter`: an instant −24 → +24 st jump at a tie; the path crossfade unison ↔ shifted; the dip bottom | Sines 82 – 880 Hz, synthetic strings and `lead-clean`, steps 0 / +12 / −12 / +24 / −24 / +7 in every order, `glide` 0. gfx-pitch's own measure (the HF burst re the peak, its "Clicks" row): ≤ −50 dB at every tie (gfx-pitch's bound; its +12 in 0 ms measured −74 dB through the slew), ≤ −60 dB at untied boundaries. Pitch on target within 5 ¢ from 5 ms after the boundary. Ties unison ↔ shifted: the 10 ms RMS across the crossfade within 4 dB of its neighbours on `lead-clean` (recorded on sines, where a full cancel for 6 ms is possible). Fallbacks, in order: 4 st / ms slew on tied step changes; a forced 2 × 1 ms dip |
| G2 | Grid accuracy | 120 BPM from bar 3.2: every step boundary ±1 sample over 64 bars; swing pairs (1 ± s)·T exact; Pick on Beat never makes a step < ½ T. **gfx-killswitch's renders byte-identical before and after its move to `stepclock`** (every preset, 44.1 – 192 kHz, transport playing and stopped) |
| G3 | Pick / Note restarts | `funk`, `clean`: one restart per pick, none on low-string ripple, ≤ 2 ms after the onset; Note: one restart per hammer-on on a legato phrase, ≤ 40 ms after it, none on a 1 st bend, and **never two restarts for one picked note** (the hold-off of §3.2) |
| G4 | Scale mode on lead lines | `lead`, `lead-clean`: output pitch in the scale ≥ 95 % of voiced shifted-step frames (gfx-pitch harmony: 95.5 %). With the Up figure (first shifted step one step after the pick), 1/16 at 100 – 160 BPM: that step in tune from its first 5 ms ≥ 95 %. With a Custom pattern starting on +4 (the worst case of §3.5): time from the pick to the in-key interval, median ≤ 30 ms, recorded |
| G5 | Re-pick | On the 1 ms RMS envelope: each replayed step's first 20 ms correlate ≥ 0.9 with the original attack's envelope; its rise (−20 dB to the peak) ≤ the original's + 3 ms; onset within ±2 ms of the step boundary when the tap could change λ early (§3.4), within λ + 2 ms otherwise; pitch on the step's interval within 10 ¢ from 30 ms on. Fallback: `CenteredShifter::retrigger()` (§3.4) |
| **G6** | Poly chord steps | Ten held chords stepping 0 / +7 / +12 / +5 at 1/16, 120 and 180 BPM: partials on target ≥ −3 dB mean (gfx-pitch `poly_metric`) from 15 ms after each boundary; the previous step's partials ≤ −30 dB 20 ms after it; HF burst at the boundary ≤ −50 dB. If the 20 ms figure fails, Poly's `edge` floor rises and a rate limit is written in the help and the AI guide |

## 4. Parameters

All ids new (new block) except those shared with neighbours, which keep meaning and unit: `mix` (gfx-pitch's
equal-power law), `shift`, `harmony`, `key`, `scale` (gfx-pitch, same options and order, so golem's `song_key`
expansion applies), `sync` (contract list), `trigger`, `sens`, `rate`, `pattern`, `steps`, `accent`, `swing`, `restart`
(gfx-killswitch's ids; `pattern` is its firing bitmask, which is why the named sequences are `figure`; `trigger`
starts with killswitch's three options in its order), `order`, `s1` … `s16`, `hold`, `step` (gfx-seqfilter's forms,
designed the same day: same naming, `order`'s first four options in its order), `length` (killswitch's id,
here 5 – 100 %: an arpeggio step may be fully legato), `glide` (gfx-pitch, ms), `level`, `bypass`. Linear ranges,
enums append-only, integers as nih-plug `IntParam`. **No default depends on another parameter**: the built-in
figures own their steps, gates, ties and step count; the Custom step parameters act **only in Custom**
(greyed otherwise) and default to an 8-step up-down arpeggio.

### 4.1 Front panel (the face)

| id | Name | Kind | Range | Default | Unit | Smoothing | EXP | Help |
|---|---|---|---|---|---|---|---|---|
| `figure` | Figure | enum | Up · Down · Up-Down · Seventh · Octaves · Octave Drop · Fifths · Power Climb · Trill · Pedal · Cascade · Gallop · Swoop · Custom | Up | — | latched at a step boundary | | The named step sequence (§4.4); Custom = the 16 step settings. Printed "Pattern" on the face if Raph prefers (review, R1) |
| `sync` | Sync | enum | Off · 4/1 · 2/1 · 1/1 · 1/2 · 1/2• · 1/2T · 1/4 · 1/4• · 1/4T · 1/8 · 1/8• · 1/8T · 1/16 · 1/16• · 1/16T · 1/32 | 1/16 | — | latched | | Step length at the host tempo; Off = `rate` |
| `mix` | Mix | float | 0 – 100 | 50 | % | exp_smooth | ✓ | Equal-power dry / wet (gfx-pitch's law); unison steps keep the same loudness (§3.6) |
| `length` | Length | float | 5 – 100 | 75 | % | exp_smooth | ✓ | Open part of each step: staccato to legato |
| `glide` | Glide | float | 0 – 500 | 0 | ms | read per pitch change | ✓ | Pitch slide between steps while the gate is open (ties, `length` 100 %) |
| `swing` | Swing | float | 0 – 75 | 0 | % | latched | | Pairs of steps last (1 ± swing)·T |

### 4.2 Expert groups

**Steps** (Custom only; group widget `step-grid`, §5.3)

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `s1` … `s16` | Step 1 … Step 16 | int | −24 – +24 | 0 4 7 12 12 7 4 0, then 0 × 8 | st | Interval of each step; in Scale mode the scale step it names (+4 / +3 a third, +7 a fifth) |
| `steps` | Steps | int | 1 – 16 | 8 | — | Pattern length (killswitch's id) |
| `pattern` | Gates | int | 1 – 65,535 | 65,535 | — | 16-bit firing mask, bit 0 = step 1: a clear bit is a rest (gfx-killswitch's and gfx-seqfilter's id, range and bit order) |
| `ties` | Ties | int | 0 – 65,535 | 0 | — | Bit k (bit 0 = step 1): step k is held into the step played next (legato, glide); the flag sits on the outgoing step |
| `accent` | Accents | int | 0 – 65,535 | 0 | — | Accent mask (killswitch's id); unaccented steps at −`accent_depth`; 0 = no accents |
| `order` | Order | enum | Forward · Reverse · Ping-pong · Random · Pendulum · Walk | Forward | — | Playback order; applies to every figure (not only Custom) |
| `accent_depth` | Accent Depth | float | 0 – 12 | 0 | dB | Level of unaccented steps below accented ones (Custom: the built-in figures own no accents) |

**Rhythm**

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `trigger` | Trigger | enum | Engage · Pick · Beat · Note · Pick on Beat | Pick | — | What restarts the pattern at step 1 (§3.2) |
| `sens` | Sensitivity | float | 0 – 100 | 50 | % | Pick detector (killswitch's mapping). No `depends`: Pick, Note, Pick on Beat and Re-pick all use it |
| `rate` | Rate | float | 1 – 30 | 8 | Hz | Steps per second when `sync` = Off; EXP ✓ |
| `repeats` | Repeats | int | 0 – 16 | 0 | — | Passes of the pattern after a restart; 0 = loop. Ignored (loop) with Beat while the transport plays |
| `edge` | Edge | float | 0.5 – 20 | 3 | ms | Fade of each step's gate, clamped to 45 % of its open part; at least 5 ms on the Poly engine |
| `restart` | Restart | bool | off / on | off | — | Each off → on edge restarts the pattern (killswitch's id; not a gesture) |
| `hold` | Hold | bool | off / on | off | — | **Gesture** (footswitch): while on, the sounding step is frozen, gate open; the clock runs on and the pattern rejoins it on release. Never stored on |

**Pitch**

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `harmony` | Harmony | enum | Off · Scale | Off | — | Scale: intervals land in `key` / `scale` above the played note (gfx-pitch's law) |
| `key` | Key | enum | C · C# · D · Eb · E · F · F# · G · Ab · A · Bb · B | C | — | golem sets it from the song (`song_key`); `depends` harmony = Scale |
| `scale` | Scale | enum | gfx-pitch's ten, same order | Major | — | `depends` harmony = Scale |
| `shift` | Transpose | float | −24 – +24 | 0 | st | Chromatic offset added to every step (EXP ✓: a whammy over the arpeggio); 10 ms one-pole + 1 st / ms slew |
| `artic` | Articulation | enum | Sustain · Re-pick | Sustain | — | Re-pick: each untied step replays the note's attack (§3.4); `depends` engine = Mono |

**Output and engine**

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `level` | Level | float | −24 – +12 | 0 | dB | Output trim (preset levelling); exp_smooth |
| `pan` | Step Pan | float | 0 – 100 | 0 | % | 2 / 2: alternate steps left / right |
| `engine` | Engine | enum | Mono · Poly | Mono | — | **setup_only**, structural. Mono: single notes, splice shifter. Poly: chords move together (phase vocoder), Sustain only |
| `range` | Range | enum | Guitar · Bass | Guitar | — | **setup_only**, structural. Mono's centre 12 / 24 ms and YIN's floor 75 / 38 Hz |
| `align` | Align Dry | bool | off / on | off | — | **setup_only**, structural. On: reports the engine's latency and delays the dry (studio, mixes with unison ties) |
| `bypass` | Bypass | bool | off / on | off | — | `make_bypass` |

**Meters** (read-only): `step` (0 = idle / repeats done, 1 – 16 = sounding step: golem's grid highlights it), `note`
(0 – 11 the tracked pitch class, 12 = none).

**Gestures**: `hold` (groups.json `gestures`). EXP targets: `mix`, `length`, `glide`, `shift`, `rate`.

### 4.3 Groups (for `visuals/data/groups.json`)

```json
"gfx-arp": [
  {"id": "steps", "name": "Steps", "custom": null, "widget": "step-grid",
   "params": ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10",
              "s11", "s12", "s13", "s14", "s15", "s16", "steps", "pattern", "ties", "accent",
              "order", "accent_depth"]},
  {"id": "rhythm", "name": "Rhythm", "custom": null, "params": ["trigger", "sens", "rate", "repeats", "edge", "restart", "hold"]},
  {"id": "pitch", "name": "Pitch", "custom": null, "params": ["harmony", "key", "scale", "shift", "artic"]},
  {"id": "output", "name": "Output", "custom": null, "params": ["level", "pan", "engine", "range", "align", "bypass"]}
]
```

`depends`: `s1` … `s16`, `steps`, `pattern`, `ties`, `accent`, `accent_depth` → `figure` = Custom; `rate` → `sync` = Off; `key`, `scale` → `harmony` = Scale; `artic` → `engine` = Mono. `gestures`: `"gfx-arp": ["hold"]`.
(The `widget` key is a proposal to golem-rack, §5.3; until golem reads it, build-descriptors must pass it through
or the coding agent drops it from groups.json.)

### 4.4 The built-in patterns (owned voicing)

Intervals in semitones; in Scale mode each becomes the scale step it names. `.` = rest, `_` = tie into the next step.
No built-in figure owns accents. With `harmony` Off, Up, Down, Up-Down, Seventh, Pedal, Cascade and Trill are major
(a dominant seventh for Seventh); Octaves, Octave Drop, Fifths, Power Climb, Gallop and Swoop fit any key. The enum
grows at the end, after Custom.

| Pattern | Steps | Intervals | Gates / ties | In C major on D (Scale) |
|---|---|---|---|---|
| Up | 4 | 0 4 7 12 | all on | D F A D' |
| Down | 4 | 12 7 4 0 | all on | D' A F D |
| Up-Down | 6 | 0 4 7 12 7 4 | all on (6 against 4: a polyrhythm at 1/16) | D F A D' A F |
| Seventh | 4 | 0 4 7 10 | all on | D F A C' |
| Octaves | 2 | 0 12 | all on | D D' |
| Octave Drop | 2 | 0 −12 | all on | D D, |
| Fifths | 4 | 0 7 12 7 | all on | D A D' A |
| Power Climb | 4 | 0 7 12 19 | all on | D A D' A' |
| Trill | 2 | 0 2 | all on | D E |
| Pedal | 8 | 0 7 0 9 0 12 0 9 | all on | D A D B D D' D B |
| Cascade | 8 | 19 16 12 7 4 0 −5 −12 | all on | A' F' D' A F D A, D, |
| Gallop | 4 | 0 0 12 7 | step 1 `_` (long – short – short) | D… D' A |
| Swoop | 4 | 0 7 12 12 | steps 1, 2 `_` (glide **half** a step each, so the fifth and the octave are each held half a step), step 4 `.` | D ↗ A ↗ D' · |
| Custom | `steps` | `s1` … `s16` | `pattern`, `ties`, `accent` | — |

## 5. golem integration

### 5.1 Catalogue entry (proposal, catalogue v55+)

```json
{"type": "arpeggiator", "name": "Arpeggiator", "category": "pitch", "engine": "plugin",
 "plugin": "VST3: GoleM FX Arp (GoleM)", "short": "Arp", "color": "#00ffb0", "roles": ["guitar", "bass", "keys", "voice"],
 "params": [
  {"id": "figure", "name": "Figure", "type": "enum", "options": ["Up", "Down", "Up-Down", "Seventh", "Octaves", "Octave Drop", "Fifths", "Power Climb", "Trill", "Pedal", "Cascade", "Gallop", "Swoop", "Custom"], "default": "Up"},
  {"id": "sync", "name": "Sync", "type": "enum", "options": ["Off", "4/1", "2/1", "1/1", "1/2", "1/2•", "1/2T", "1/4", "1/4•", "1/4T", "1/8", "1/8•", "1/8T", "1/16", "1/16•", "1/16T", "1/32"], "default": "1/16", "widget": "chips"},
  {"id": "mix", "name": "Mix", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0, "exp": true},
  {"id": "length", "name": "Length", "min": 5, "max": 100, "default": 75, "unit": "%", "fmt": 0, "exp": true},
  {"id": "glide", "name": "Glide", "min": 0, "max": 500, "default": 0, "unit": "ms", "fmt": 0, "exp": true},
  {"id": "swing", "name": "Swing", "min": 0, "max": 75, "default": 0, "unit": "%", "fmt": 0},
  {"id": "trigger", "name": "Trigger", "type": "enum", "options": ["Engage", "Pick", "Beat", "Note", "Pick on Beat"], "default": "Pick", "widget": "chips"},
  {"id": "harmony", "name": "Harmony", "type": "enum", "options": ["Off", "Scale"], "default": "Off"},
  {"id": "key", "name": "Key", "type": "enum", "options": ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"], "default": "C"},
  {"id": "scale", "name": "Scale", "type": "enum", "options": ["Major", "Minor", "Harmonic Minor", "Melodic Minor", "Dorian", "Phrygian", "Lydian", "Mixolydian", "Major Pentatonic", "Minor Pentatonic"], "default": "Major"},
  {"id": "song_key", "type": "bool", "default": true, "label": "Song key", "note": "VIRTUAL, as the pitch block's: Key and Scale follow the song when Harmony = Scale"}
 ],
 "note": "golem-fx arpeggiator: each note you play becomes a tempo-synced pattern of pitch steps, in the song's key (Harmony = Scale), restarted by each pick or locked to the grid (Trigger). Re-pick replays the pick's attack on every step. Single notes (Mono engine); chords move together (Poly). No latency on the dry; shifted steps trail by 12 ms inside their own gates. Before the amp, after a tuner and a gate.",
 "quarantine": "golem-fx only: no original plugin plays this block. Offered where golem-fx plays it (Golem Engine, or REAPER with the plugin installed); elsewhere out of the drawer, the AI vocabulary and the compile."}
```

### 5.2 What golem-rack must do

1. Add the type (catalogue, engine table, `golem-blocks.json` snapshot on our side).
2. **Song key**: extend `compile_rig`'s `_expand_pitch_harmony` to the `arpeggiator` type (same ids `harmony`, `key`,
   `scale`, same option order as `pitch`; the catalogue entry lists them, as `pitch`'s does: the review added them).
3. Map the `hold` gesture to a footswitch (momentary), like `pitch.bend`; `restart` optionally on a second switch.
4. Transport: Beat and Pick on Beat need the backing track's position (already given to killswitch).
5. **Step grid** (§5.3), shared with gfx-killswitch's `pattern` / `steps` / `accent` (an open point of the review since
   2026-11-12).

### 5.3 How the steps appear in golem's Designer

Today, without any golem change, the descriptor lists `s1` … `s16` as stepped knobs (`kind` float, `step` 1,
−24 … +24, killswitch's IntParam form) and the masks as integers: usable, ugly. Presets and the AI pick patterns by
name, so most users never open Custom.

Proposed widget (`"widget": "step-grid"` on the group): sixteen columns, each a vertical slider snapping to semitones
(labelled with the interval name: P5, M3, 8va…), the column count cut at `steps` (a draggable end marker), three toggle
rows under the columns writing the bits of `pattern` (Gate), `ties` (Tie), `accent` (Accent), and the `step` meter
lighting the sounding column. The same widget with only the Gate and Accent rows serves gfx-killswitch. Descriptor
hint (proposal): `"grid": {"values": ["s1", …, "s16"], "length": "steps", "rows": {"pattern": "Gate", "ties":
"Tie", "accent": "Accent"}, "meter": "step"}`.

### 5.4 What golem.fm's AI should know

Pick a pattern preset by id; Scale presets follow the song key; Pick-trigger presets for live playing without a
click, Beat presets only with a backing track; Poly presets for chords; never two arpeggiators or an arpeggiator and
a killswitch on one lane (double gating); delay after it multiplies the pattern (good), drive after it is fine, drive
**before** it in Scale mode hurts the note detection a little (YIN on clipped signal) [I].

## 6. Factory presets (`presets/gfx-arp.json`)

All `level_db` 0 until `tools/preset-levels.py gfx-arp` sets `level` (memory rule: levelled before a tag; `hold`
never stored on). Refs are `verified: false` (no source checked).

```json
[
 {"id": "triad-up-sixteenths", "type": "arpeggiator", "name": "Triad up in sixteenths",
  "desc": "Root, third, fifth, octave of each note in the song's key, sixteenths restarted by every pick",
  "inst": "guitar", "genres": ["rock", "pop"], "subgenres": ["progressive-rock", "synth-pop"], "gain": "clean", "use": "rhythm",
  "refs": [], "level_db": 0, "sync": "1/16", "tags": ["modern"], "default": true,
  "params": {"figure": "Up", "sync": "1/16", "harmony": "Scale", "trigger": "Pick", "mix": 50, "length": 75}},
 {"id": "updown-repick-harp", "type": "arpeggiator", "name": "Plucked harp run",
  "desc": "Up-down triad where every step replays the pick's attack: a plucked, harp-like arpeggio in key",
  "inst": "guitar", "genres": ["rock", "pop"], "subgenres": ["post-rock", "dream-pop"], "gain": "clean", "use": "texture",
  "refs": [], "level_db": 0, "sync": "1/16T", "tags": ["dreamy"], "default": false,
  "params": {"figure": "Up-Down", "sync": "1/16T", "trigger": "Pick", "harmony": "Scale", "artic": "Re-pick", "mix": 60, "length": 90}},
 {"id": "pedal-tone-shred", "type": "arpeggiator", "name": "Pedal-tone run",
  "desc": "Alternates the played note with a climbing sixth, octave and fifth in key: a pedal-tone lead figure",
  "inst": "guitar", "genres": ["metal", "rock"], "subgenres": ["progressive-metal", "progressive-rock"], "gain": "high", "use": "lead",
  "refs": [], "level_db": 0, "sync": "1/16", "tags": ["aggressive"], "default": false,
  "params": {"figure": "Pedal", "sync": "1/16", "trigger": "Pick", "harmony": "Scale", "mix": 70, "length": 85}},
 {"id": "cascade-glide-ambient", "type": "arpeggiator", "name": "Falling cascade",
  "desc": "Eight steps falling from an octave and a fifth above to an octave below, gliding, under the dry",
  "inst": "guitar", "genres": ["rock", "electronic"], "subgenres": ["post-rock", "ambient"], "gain": "clean", "use": "ambient",
  "refs": [], "level_db": 0, "sync": "1/8", "tags": ["dreamy", "wide"], "default": false,
  "params": {"figure": "Cascade", "sync": "1/8", "trigger": "Pick", "harmony": "Scale", "glide": 60, "length": 100, "mix": 40, "pan": 60}},
 {"id": "fifths-grid-trance", "type": "arpeggiator", "name": "Fifths on the grid",
  "desc": "Root, fifth, octave, fifth locked to the backing track's sixteenths, short gates, fully wet",
  "inst": "guitar", "genres": ["electronic"], "subgenres": ["trance", "synthwave"], "gain": "clean", "use": "rhythm",
  "refs": [], "level_db": 0, "sync": "1/16", "tags": ["tight"], "default": false,
  "params": {"figure": "Fifths", "sync": "1/16", "trigger": "Beat", "mix": 100, "length": 45, "edge": 2}},
 {"id": "octave-pulse-bass", "type": "arpeggiator", "name": "Octave pulse bass",
  "desc": "Each bass note alternates with its octave in eighths on the grid: the disco and synth-pop bass line",
  "inst": "bass", "genres": ["electronic", "pop"], "subgenres": ["nu-disco", "synth-pop"], "gain": "clean", "use": "rhythm",
  "refs": [], "level_db": 0, "sync": "1/8", "tags": ["tight"], "default": true,
  "params": {"figure": "Octaves", "sync": "1/8", "trigger": "Pick on Beat", "range": "Bass", "mix": 100, "length": 70}},
 {"id": "seventh-swing", "type": "arpeggiator", "name": "Swung seventh arpeggio",
  "desc": "Root, third, fifth, seventh of the note in key, swung eighths, blended under the dry",
  "inst": "guitar", "genres": ["jazz", "rock"], "subgenres": ["funk-rock"], "gain": "clean", "use": "rhythm",
  "refs": [], "level_db": 0, "sync": "1/8", "tags": ["warm"], "default": false,
  "params": {"figure": "Seventh", "sync": "1/8", "trigger": "Pick", "harmony": "Scale", "swing": 33, "mix": 45, "length": 70}},
 {"id": "trill-thirty-seconds", "type": "arpeggiator", "name": "Machine trill",
  "desc": "A scale-step trill in thirty-seconds over every held note, legato gates",
  "inst": "guitar", "genres": ["metal", "rock"], "subgenres": ["progressive-metal", "math-rock"], "gain": "any", "use": "lead",
  "refs": [], "level_db": 0, "sync": "1/32", "tags": ["extreme"], "default": false,
  "params": {"figure": "Trill", "sync": "1/32", "trigger": "Pick", "harmony": "Scale", "mix": 60, "length": 95}},
 {"id": "gallop-octaves", "type": "arpeggiator", "name": "Gallop octaves",
  "desc": "Long-short-short gallop of root, octave and fifth in sixteenths, restarted by each pick",
  "inst": "guitar", "genres": ["metal"], "subgenres": ["heavy-metal", "progressive-metal"], "gain": "high", "use": "rhythm",
  "refs": [], "level_db": 0, "sync": "1/16", "tags": ["aggressive", "tight"], "default": false,
  "params": {"figure": "Gallop", "sync": "1/16", "trigger": "Pick", "mix": 60, "length": 80}},
 {"id": "power-climb-eighths", "type": "arpeggiator", "name": "Power climb",
  "desc": "Root, fifth, octave, octave plus fifth in eighths: a stacked power-chord climb from one note",
  "inst": "guitar", "genres": ["rock"], "subgenres": ["indie-rock", "space-rock"], "gain": "crunch", "use": "lead",
  "refs": [], "level_db": 0, "sync": "1/8", "tags": ["bright"], "default": false,
  "params": {"figure": "Power Climb", "sync": "1/8", "trigger": "Pick", "mix": 50, "length": 80}},
 {"id": "swoop-synth-lead", "type": "arpeggiator", "name": "Swooping synth lead",
  "desc": "Root glides to the fifth and the octave then rests: a portamento synth-lead figure, fully wet",
  "inst": "guitar", "genres": ["electronic", "pop"], "subgenres": ["synthwave", "electropop"], "gain": "any", "use": "lead",
  "refs": [], "level_db": 0, "sync": "1/8", "tags": ["modern"], "default": false,
  "params": {"figure": "Swoop", "sync": "1/8", "trigger": "Pick", "harmony": "Scale", "mix": 100}},
 {"id": "chord-octave-steps", "type": "arpeggiator", "name": "Chord octave steps",
  "desc": "Whole chords jump between unison and the octave in eighths on the Poly engine",
  "inst": "guitar", "genres": ["rock", "pop"], "subgenres": ["indie-rock", "dance-pop"], "gain": "clean", "use": "rhythm",
  "refs": [], "level_db": 0, "sync": "1/8", "tags": ["bright"], "default": false,
  "params": {"figure": "Octaves", "sync": "1/8", "trigger": "Pick", "engine": "Poly", "mix": 60, "length": 80}},
 {"id": "keys-updown-grid", "type": "arpeggiator", "name": "Keys up-down on the grid",
  "desc": "A held keys chord stepped up and down a triad on the grid (Poly, chromatic intervals)",
  "inst": "keys", "genres": ["electronic", "pop"], "subgenres": ["electronica", "synth-pop"], "gain": "clean", "use": "texture",
  "refs": [], "level_db": 0, "sync": "1/16", "tags": ["modern"], "default": true,
  "params": {"figure": "Up-Down", "sync": "1/16", "engine": "Poly", "trigger": "Beat", "mix": 50, "length": 80}},
 {"id": "voice-octave-stutter", "type": "arpeggiator", "name": "Vocal octave stutter",
  "desc": "The voice alternates with its octave in short sixteenth gates under the dry: an electronic vocal chop",
  "inst": "voice", "genres": ["electronic", "pop"], "subgenres": ["electropop"], "gain": "any", "use": "texture",
  "refs": [], "level_db": 0, "sync": "1/16", "tags": ["modern"], "default": true,
  "params": {"figure": "Octaves", "sync": "1/16", "trigger": "Beat", "mix": 40, "length": 50}},
 {"id": "custom-high-pedal", "type": "arpeggiator", "name": "High pedal zigzag",
  "desc": "Custom eight steps: the octave above returns between a fifth, a third and a fifth, last step tied",
  "inst": "guitar", "genres": ["rock"], "subgenres": ["math-rock", "progressive-rock"], "gain": "clean", "use": "lead",
  "refs": [], "level_db": 0, "sync": "1/16", "tags": ["bright"], "default": false,
  "params": {"figure": "Custom", "trigger": "Pick", "harmony": "Scale", "steps": 8,
             "s1": 0, "s2": 12, "s3": 7, "s4": 12, "s5": 4, "s6": 12, "s7": 7, "s8": 12,
             "pattern": 65535, "ties": 128, "accent": 17, "accent_depth": 4, "mix": 60, "length": 75}}
]
```

(`ties` 128 = bit 7 = step 8 tied into step 1; `accent` 17 = steps 1 and 5. Every preset writes `trigger`: the export
completes a preset with the plugin's defaults, and the default trigger is one of Raph's open choices.)

## 7. golem.fm AI guide entry (`visuals/data/ai.json`)

```json
"gfx-arp": {
 "purpose": "Arpeggiator from a guitar, bass, keys or voice: each note becomes a tempo-synced pattern of pitch steps, in the song key, restarted by the pick.",
 "roles": ["guitar", "bass", "keys", "voice"],
 "position": "pre-amp",
 "position_note": "after tuner / gate / comp, before drive or amp; delay and reverb after it multiply the pattern",
 "pairs_well_with": [
  {"id": "delay", "why": "a synced delay after the arpeggio turns it into a cascade"},
  {"id": "reverb", "why": "reverb after it smooths the step gates into a pad"}
 ],
 "avoid": [
  {"id": "killswitch", "why": "two step gates on one lane fight each other"},
  {"id": "gfx-pitch", "why": "a second shifter before it confuses the note tracking used by Scale presets"}
 ],
 "cpu": "medium",
 "cpu_note": "estimate 0.5-0.9 us per mono sample at 48 kHz (gfx-pitch's shifter + YIN); to be measured by gfx-bench",
 "setup_only": ["engine", "range", "align"]
}
```

## 8. Visuals

- **Family and finish**: Metal, **Anodized** (the pitch family's default; no `CRATE_FINISH` entry needed).
- **Hue**: `'gfx-arp': '#00ffb0'` in `METAL_CRATE_HUE`, *neon mint*: a step sequencer's lit LEDs. ΔE*ab (CIE76,
  computed here) 33 to modulation's green, 47 to gfx-cab's teal, 54 to gfx-glitch's lime; far from every magenta of
  the pitch family, which the rune carries instead. Against the six pedals designed in parallel (review): 17.5 to gfx-talkbox's draft mint `#61f2b8`, which changes (the mint stays here); 78 to gfx-seqfilter's chartreuse; the others further.
- **Rune colour**: `RUNE_LIGHT['gfx-arp'] = '#5a0840'`, a deep magenta of the pitch family (corrected by the review:
  the draft's `#ff2f9a` has a contrast of 2.6 : 1 on the mint body, L* 89; this one 10.3 : 1). A light body takes a
  dark rune, as gfx-seqfilter's and gfx-suppressor's; it still ties the pedal to its family.
- **Motif** `arp` (`MOTIF['gfx-arp'] = 'arp'`): a **piano roll**. Two fields in the rune band, left and right of the
  cartouche, clear of the knobs (gfx-organ's `drawbars` geometry: `field(6, cx − cw/2 − 6)` and
  `field(cx + cw/2 + 6, W − 6)`, top = cy − ch/2, height = ch). Each field: a faint baseline at the bottom (opacity
  .45), eight step slots of equal width; in each slot a horizontal bar 70 % of the slot wide, 2.5 × the stroke thick,
  its height = the interval on a 0 – 12 scale (0 at the bottom, 12 at the top). Left field: the Up pattern twice
  (0 4 7 12 0 4 7 12), opacity 1 for steps 1 and 5 (accents), .7 otherwise. Right field: Swoop then Pedal's first
  half: slot 1 at 0, a thin diagonal (stroke 1, opacity .7) from its end to slot 2 at 7 and on to slot 3 at 12 (the
  glides), slot 4 empty (a rest: only a dot on the baseline, `stroke-width` 3.4, `v.01`), slots 5 – 8 at 0 7 0 9
  scaled. Under each field, eight dots on the baseline (the step clock), the dot under the right field's slot 5 at
  opacity 1, the others .35. It says: notes as steps, in time.
- **Face** (`visuals/data/faces.json`):
  `"gfx-arp": {"name": "Arp", "blocks": ["arpeggiator"], "knobs": ["mix", "length", "glide", "swing"], "selectors": ["figure", "sync"], "category": "pitch", "color": "#00ffb0"}`.
  Labels as the parameter names (Mix, Length, Glide, Swing; selectors print the pattern name and the note value).
- **Glyph** (`visuals/data/glyphs.json`, type `arpeggiator`), 24 × 24, stroked in currentColor: three rising step bars, a
  return to the root, the step clock under them:

  ```json
  "arpeggiator": {"label": "Arpeggiator (gfx)", "uni": "⋰",
   "svg": "<path d='M2.5 16h4M8.5 11.5h4M14.5 7h4M19.5 16h2'/><path d='M2.5 20.5h19' opacity='.45'/><path d='M4.5 20.5v.01M10.5 20.5v.01M16.5 20.5v.01M20.5 20.5v.01' stroke-width='3.4'/>"}
  ```

  Distinct from `pitch` (♯ hatching), `killswitch` (cut bars) and `guitar-organ` (drawbars): bars are horizontal and
  climb.

## 9. gfx-bench: what "done" means

Common checks (load, every parameter, silence after burst, NaN, determinism bit for bit, every rate 44.1 / 48 / 96 /
192 kHz, latency measured = reported in both `align` states and both engines, no allocation in `process`), plus:

| Check | Pass |
|---|---|
| Identity | `figure` Custom, all steps 0, `ties` 65,535, `length` 100 %, `mix` 100 %, `align` off: output = input, null ≤ −120 dB |
| G1 – G6 | §3.9 numbers |
| Tuning | every step interval −24 … +24 st on 82 – 880 Hz sines: in tune within 0.2 ¢ (Mono, Guitar), as gfx-pitch. **Bass range** (centre 24 ms, search 12 ms: never measured, gfx-pitch has no such range): the same on 41 – 330 Hz |
| Tied unison | Custom 0 +7 0 +7, all tied, `mix` 50 %, `align` off: each unison step nulls against the input (≤ −90 dB) from 5 ms after its boundary: no comb |
| Zero latency | `align` off: reported 0; the dry at `mix` 0 % and every unison step null against the undelayed input |
| Unison coherence | `mix` 25 / 50 / 75 %: a unison step and a +7 step within ±0.5 dB RMS on `clean` (output = dry + wet, measured over the open part of each step) |
| Gate edges | 1/32 at 200 BPM, `edge` 20 ms: every step reaches its open and closed level (killswitch's check) |
| Repeats | `repeats` 1 / 3: exactly 1 / 3 passes after a pick, then `step` = 0 and the wet ≤ −90 dB |
| Hold | `hold` on mid-step: pitch constant ±0.5 ¢, gate open; on release the next boundary is the clock's own (Beat: the grid; Pick: the restart's), as if `hold` had not been pressed |
| Re-pick cap | a note held 5 s: steps after 4 s play the live input, no click at the switch (≤ −60 dB burst) |
| Scale | C major, D played: Up gives D F A D' (pitch-class check on the output, ±15 ¢) |
| Poly | `chord-octave-steps` on golem's chord DIs: G6; no step leaves a burst above −50 dB |
| EXP | `mix`, `length`, `shift` 50 Hz-stepped sweeps: control-rate sidebands ≤ −80 dB (contract) |
| CPU | Mono, Scale, Re-pick, 48 kHz: ≤ 1.5 µs / sample mono; Poly ≤ 1 µs on chords |

**Listening renders** (`bench-out/arp/`): every preset on golem's `clean`, `lead-clean`, `funk` DIs (guitar), the bass
takes (`octave-pulse-bass`), the sung phrase (`voice-octave-stutter`), a keys render (`keys-updown-grid`), each at
100 and 140 BPM with the transport playing from bar 3.2, and Pick-trigger presets free-running. A/B of Sustain vs
Re-pick on the same phrase.

## 10. Applications

| Use | Settings to start from | Feature that matters |
|---|---|---|
| In-key synth-pop / prog arpeggio from held notes | Up, 1/16, Harmony Scale, Pick, mix 50 % | Scale law: each note gets its key's triad; pick restart |
| Harp / marimba runs behind a singer | Up-Down, 1/16T, Re-pick, mix 60 %, then reverb | Re-pick: every step is a fresh attack |
| Trance / synthwave gate locked to the track | Fifths, 1/16, Beat, mix 100 %, length 45 % | Host-position clock, steps on the grid |
| Disco / synth-pop octave bass | Octaves, 1/8, Pick on Beat, Range Bass, mix 100 % | Pick resets the pattern, the grid stays |
| Shred pedal-tone figures from one fretted note | Pedal, 1/16, Scale, high-gain amp after | Mono shifter before the drive; in-key sixth |
| Ambient cascades | Cascade, 1/8, glide 60 ms, length 100 %, pan 60 %, delay after | Glide on legato steps, step pan |
| One-shot flourish on each chord stab | Up, 1/32, repeats 1, mix 50 % | Repeats: one pass then silence |
| Whammy over a running arpeggio | any pattern, EXP on `shift` | Chromatic transpose on top, slewed |
| Fermata on a footswitch | `hold` momentary | Freezes the current step, gate open |
| Rhythmic chord stepping | Octaves or Fifths, Poly, 1/8, ≤ 140 BPM | Phase vocoder on chords |
| Keys texture | Up-Down, Poly, Beat | Keys hold chords: Poly moves them together |
| Vocal chop | Octaves, 1/16, Beat, mix 40 %, length 50 % | Short gates on a shifted voice |
| Studio take where the dry and the steps must coincide | `align` on | Reported latency, dry delayed |
| Writing your own pattern | Custom; edit `s1` … `s16`, `pattern`, `ties`, `accent` | 16 steps in semitones, masks, Designer grid |

## 11. gfx-dsp: reused and new

- **Reused unchanged**: `pitch::CenteredShifter` (configure(sr, 12 or 24, 6 or 12, 60), recentre on), `pv_shift::PvShifter`
  (Stable), `detect::{PitchDetector, NoteTracker, harmony_interval, SCALES}`, `onset::{Pick, PitchJump}`,
  `delay::DelayLine` (history, dry delay), `exp_smooth`, `smooth`, `transport`.
- **Not used**: `CenteredShifter::set_recentre` (off, §3.1). `onset::Pick` is gfx-swell's detector with the slope test;
  gfx-killswitch's inline copy stays where it is.
- **New `stepclock`** (the one shared step clock: gfx-killswitch, gfx-arp, gfx-seqfilter; the name and API below are
  the review's decision, which gfx-seqfilter's `stepseq` follows). It holds **where the pattern is**, nothing about
  what a step does: gates and edges stay in gfx-killswitch (its opening edge ends on the boundary) and gfx-arp (§3.3),
  the contour and the S&H table in gfx-seqfilter.

  ```rust
  /// Position in plain steps (f64): gfx-killswitch's arithmetic, moved as it is.
  pub struct StepClock { pos: f64, last: i64 }
  pub struct Tick { pub steps_f: f64, pub boundary: bool }      // boundary: floor(steps_f) changed (latch here)
  pub struct Pos { pub abs: i64, pub t: f64, pub len: f64 }     // absolute step, samples into it, its length
  impl StepClock {
      pub fn restart(&mut self);                                 // pos = 0, last = −1: the next tick is a boundary
      /// Free accumulator: p0 = pos; pos += 1 / step_len; (p0 − offset).max(0)
      pub fn tick_free(&mut self, step_len: f64, offset: f64) -> Tick;
      /// Host position: (pos_beats / step_beats − offset + 1e-9).max(0); anchored on beat 0
      pub fn tick_host(&mut self, pos_beats: f64, step_beats: f64, offset: f64) -> Tick;
  }
  /// Swing: pairs last (1 + s)·T and (1 − s)·T. A pure function, so a second read at another position
  /// (killswitch's `width`, seqfilter's `stereo_phase`) costs one call.
  pub fn locate(steps_f: f64, step_len: f64, swing: f64) -> Pos;
  pub fn rc(x: f64) -> f64;                                      // ½ − ½ cos πx, clamped: the raised-cosine edge

  /// Which step plays at absolute step `abs`: the order over `n` steps, passes, one step of lookahead.
  pub enum Order { Forward, Reverse, PingPong, Random, Pendulum, Walk }
  pub struct StepOrder { /* xorshift state seeded at reset, the current and next index, passes */ }
  impl StepOrder {
      pub fn reset(&mut self, seed: u64);                        // deterministic (contract); a restart does not reseed
      pub fn restart(&mut self, abs: i64);                       // step 1 at `abs` (Pick on Beat: an index origin)
      pub fn advance(&mut self, abs: i64, n: usize, order: Order) -> usize;  // call at each boundary; the index 0 … n−1
      pub fn next(&self) -> usize;                               // the step after (ties, the next ratio)
      pub fn passes(&self) -> u32;                               // completed passes since the restart (`repeats`)
  }
  ```

  Rules: Forward, Reverse, Ping-pong and Pendulum are pure functions of `abs` minus the restart origin (a loop or
  a seek in Beat mode lands on the right step); Random and Walk are drawn at each boundary from the seeded state
  (a seek draws on; Forward = gfx-killswitch's `abs % n`). Consumers latch their own settings on `Tick::boundary`.
  **Order of work**: the module is written by moving gfx-killswitch onto it first, guarded by byte-identical renders
  (G2; the `stft` migration's rule); `StepOrder` is new code and touches no killswitch render (it only uses Forward's
  `abs % n`, kept inline there if that is what byte-identity needs). `hold` is the consumer's (the clock runs on).

## 12. Open questions (as asked by the design; answered in the Review below)

For the reviewer:
1. **Zero reported latency with a 12 ms content lag on shifted steps** (§3.6): is the "unison steps live, shifted steps
   late, gates on the grid" argument sound, and is the comb on tied unison runs an acceptable limit with `align` as its
   cure? The alternative is gfx-pitch's rule (always report, dry delayed).
2. **Semitone-nominal intervals in Scale mode** (gfx-pitch's law) instead of Fractal's scale degrees: consistent with
   gfx-pitch and octave-safe in pentatonics, but a Fractal user types degrees. Keep one law?
3. **Re-pick on Poly**: forbidden in v1 (the vocoder's long analysis smears a tap jump). Worth a bench try?
4. Step changes inside a sounding shifted note at instant ratio jumps (G1): if the burst gate fails, fall back to a
   forced 2-ms dip on ties too.
5. Poly's Scale fallback (pc = key): acceptable, or should Poly in Scale use the lowest note from `multipitch` (0.4 s
   confirmation)?

For Raph:
6. **Name**: "GoleM FX Arp" (face "Arp"), or "Step Pitch", "Sequencer"? Block type `arpeggiator`.
7. **Masks vs per-step bools**: 3 × 16-bit masks (killswitch's form, needs the step-grid widget) or 48 bools
   (self-describing in today's sheet, 48 more parameters)?
8. **Step grid in golem's Designer** (§5.3), shared with killswitch: golem-rack's call.
9. Default `trigger` Pick (live, no click needed) or Beat (golem often plays with a backing track)?
10. Default `mix` 50 % (the arpeggio over the dry) or 100 % (the classic gated arpeggio)?
11. Phase 2 **chord → arpeggio** (§3.8): worth a research item after v1?
12. Hue neon mint (pale body, magenta rune): to be compared with the six parallel designs' hues.

## Sources

- Fractal Audio, *Blocks Guide*, Pitch block, Arpeggiator (p. 81), types table: https://www.fractalaudio.com/downloads/manuals/fas-guides/Fractal-Audio-Blocks-Guide.pdf
- Eventide, *H9 Algorithm Guide*, PitchFactor HarPeggiator (pp. 13 – 18), Diatonic, Crystals: https://www.bax-shop.nl/downloads/products/9000-0009-0989/eventide_h9_algorithm_guide.pdf
- Eventide forum, "Deciphering HarPeggiator Rhythms?": https://www.eventideaudio.com/?p=174420
- Meris, Hedra500 manual: https://www.meris.us/wp-content/uploads/2020/01/Meris_Hedra500_Full.pdf ; SOS review: https://www.soundonsound.com/reviews/meris-hedra
- Hologram Electronics, Microcosm manual: https://cdn.shopify.com/s/files/1/0920/2928/8752/files/MC_manual_WEB.pdf
- Meris, Enzo manual: https://www.analoguehaven.com/meris/enzo/manual.pdf
- Red Panda Particle 2, SOS review: https://www.soundonsound.com/reviews/red-panda-particle-2
- Eventide, Quadravox user guide: https://downloads.eventide.com/audio/manuals/plug-ins/Quadravox+User+Guide.pdf
- Plural (BPB 2026-04-02), WoodStepper and StepShifter (KVR): see §1.2 links
- gfx-pitch README (Whammy and Poly measurements, harmony, triggered bend), gfx-killswitch README (step clock, pick
  detector), gfx-dsp README (`detect`, `onset`, `pv_shift`, `pitch`)
- Laroche & Dolson 1999; Mauler & Martin 2007; de Cheveigné & Kawahara 2002; Verhelst & Roelands 1993; Bello et al. 2005

## As coded (v0.1.0, 2026-12-25)

**Crate.** `gfx-arp/src/lib.rs` (DSP, PARAMS: 46 entries in the order of §4), `plugin.rs` (nih-plug, mono 1 / 1
then stereo 2 / 2, generated from PARAMS: `harmony`, `key`, `scale` carry gfx-pitch's option ids), `tests.rs`
(9 behaviour tests, the gate benches ignored: `cargo test -p gfx-arp --release -- --ignored --nocapture`). gfx-dsp:
new `stepclock` (§11), `CenteredShifter::retrigger()` (new, called by nobody else). gfx-killswitch moved onto
`stepclock`, `renders_are_bit_identical_to_before_the_stepclock_move` holds the reference hash.

**Measured** (48 kHz unless said)

| Row | Bound | Measured |
|---|---|---|
| G2 killswitch renders | bit-identical | identical (FNV-1a 1421358152776681120 before and after) |
| G2 grid | ±1 sample, 64 bars | ±1 sample at 44.1 – 192 kHz; swing pairs exact; deterministic orders follow a seek |
| G1 untied boundaries | ≤ −60 dB | −93.3 dB (`length` 75 %), −79.2 dB (100 %), sines 82 – 880 Hz, steps 0 / ±12 / ±24 / +7, every order |
| G1 ties | ≤ −50 dB | −59.9 dB with the fallback dip (without: −24.5 dB; with a 4 st / ms slew: −38.8 dB) |
| G1 pitch from 5 ms | ≤ 5 ¢ | ≤ 0.23 ¢ (segments shorter than 4 periods skipped: the estimator, not the shifter; Tuning covers them) |
| G1 unison ↔ shifted ties, `lead-clean` | 10 ms RMS within 4 dB | 66 / 67 ties (median −0.12 dB, worst +6.58 dB) |
| G5 Re-pick envelope corr. | ≥ 0.9 | **0.33** worst (unison replays 0.998, octaves 0.79 – 0.98, +4 / +7 0.33 – 0.87): fails |
| G5 rise | ≤ original + 3 ms | up to +10.25 ms (low notes): fails |
| G5 onset | ±2 ms | ±0.50 ms (with the history search and a 0.5 ms pre-roll) |
| G5 pitch from 30 ms | ≤ 10 ¢ | ≤ 1 ¢ on guitar notes; 33.7 ¢ on a 55 Hz bass pedal (likely the estimator) |
| G6 targets from 15 ms | ≥ −3 dB mean | −1.25 dB (120 BPM), −1.32 dB (180 BPM); worst partial −8.6 / −17.7 dB |
| G6 previous step at 20 ms | ≤ −30 dB | **−11.7 / −20.9 dB** worst: fails as written (below) |
| G6 bursts | ≤ −50 dB | −64.2 / −61.8 dB |
| Identity | ≤ −120 dB | passes (test) |
| Tied unison null | ≤ −90 dB | passes (test) |
| Zero latency, dry at `mix` 0 | null | passes (test) |
| Unison coherence | ±0.5 dB | passes (test, `mix` 25 / 50 / 75 %) |
| Scale, D in C major | D F A D' ±15 ¢ | passes (test) |
| Repeats 1 / 3 | exact passes, wet ≤ −90 dB | passes (test) |
| Hold | pitch constant, clock runs on | passes (test) |
| Tuning, Guitar | ≤ 0.2 ¢ | **0.333 ¢** worst (82.41 Hz at −21 st, a 24.5 Hz output); 0.2 ¢ elsewhere |
| Tuning, Bass range | ≤ 0.2 ¢ | 0.201 ¢ worst (41.2 Hz at +19 st) |
| gfx-bench `check` | green | 32 / 32 at 44.1 / 48 / 96 / 192 kHz; worst step burst −114 dB |
| CPU | ≤ 1.5 µs | 0.55 µs mono, 1.14 µs stereo frame (bench, defaults); Scale ≈ +0.2, Poly + Scale ≈ 1.0 µs (render wall time) |
| Presets | ±2 dB | −1.4 … −0.0 dB (clean and funk DIs); `fifths-grid-trance` needed `level` +3.5 dB |

**Deviations and why**

- **Re-pick is out of v1** (G5, §3.9's rule): `artic` has one option, Sustain; the processor keeps the Re-pick path
  (history, pre-roll, refined onset) for the bench. The preset `updown-repick-harp` became `updown-triplet-harp`
  (Sustain, its note says what it waits for): the id was never released. Adding Re-pick later appends the option.
- **Ties between two shifted steps dip 2 × 1 ms** (G1's fallback, after the 4 st / ms slew failed at −38.8 dB): the
  splice shifter cannot jump ±24 st mid-grain without a burst. Unison ↔ shifted ties keep the 6 ms path crossfade.
- **Untied shifted steps retrigger the shifter** (`CenteredShifter::retrigger`, Mono): the new pitch starts on a
  fresh grain (untied bursts −53 → −79 dB).
- **Unison gain** is 1 − cos θ (the design's tan(θ / 2) alone left the null at −18 dB): the unison step then nulls
  and keeps the shifted step's loudness.
- **G6's previous-step row**: the profile over time (40 ms windows 20 – 120 ms after the boundary) is flat, and the
  same chords held on one interval read −19.5 … −45.7 dB at those frequencies: what remains is mostly the phase
  vocoder's stationary floor (gfx-pitch Poly's engine), not the previous step. One chord (G B D G, low) stays ~10 dB
  above its floor through 120 ms. §3.9's fallback (raise Poly's edge floor) cannot lower a stationary floor, so the
  DSP is unchanged and the rate limit is written instead: Poly chord steps at 1/8 or slower (the `engine` help and
  the AI guide's cpu_note). `chord-octave-steps` is at 1/8; `keys-updown-grid` is Poly at 1/16 untied (its gate
  closes 20 % of each step): to hear.
- **Tuning 0.333 ¢** at a 24.5 Hz output (82 Hz −21 st), over the 0.2 ¢ bound: recorded, not hidden; inaudible.
- `widget: "step-grid"` (§4.3) is left out of groups.json: build-descriptors does not pass it through; it stays a
  proposal to golem-rack (§5.3).
- `artic` depends on `engine` = Mono (§4.3) is kept though it has one option today.

**Not done (open)**

- **G3** (Pick / Note restarts on `funk`, `clean`; Note on a legato phrase) and **G4** (Scale on `lead`,
  `lead-clean`) are not run: they need annotated takes (picks, hammer-ons). The behaviour tests cover one restart
  per synthetic pick.
- The listening renders (`bench-out/arp/`), the EXP sideband row and the Re-pick cap row (Re-pick is out).
- Raph's takes: Poly chords on a real strum, the voice and keys presets (no take), Bass presets on the bass DIs.

**Dormant bypass** (after v0.1.0, golem-rack's request; gfx-fuzz the reference). Before, gfx-bench measured
495 ns / frame bypassed against 288 playing. Now, once the crossfade has settled with no structural dip
running, only the dry runs: the history keeps being written, and with `align` the dry is read λ back from it.
From the settled sample the output is the input bit for bit, delayed by the reported latency with `align`:
10.0 ms after the switch (`tests::dormant`, blocks 32 – 128, L = R and L ≠ R, Pick, Engage / Poly and
`align`). 0.3 – 0.5 ns / frame without `align` and 2.4 – 2.6 with it, against 240 – 916 on (gfx-bench: 1 vs
282 ns).

On the way to bypass the knobs hold. An `engine`, `range` or `align` change made while bypassed no longer dips
the dry (it did: the structural gate scaled the whole output); it waits for the wake. The exception is a change
of the dry's own latency: then the dry dips as it does on, the new latency is reported at once, and the input
delayed by it is back bit for bit 108 ms later (576 → 479 or 0 samples). The pedal is then dormant again.

Switched on, the detectors, the pattern, the smoothers and the shifters restart from rest on the current
settings. The history is kept. Engaging restarts the free clock, as it always did (Engage: step 1 at the
switch). Synced to the host (Beat), the clock and the pattern's position are the transport's: the woken pattern
is on the same step as an arp that was on all along from the wake on (sync 1/16 and 1/8, rule 7).

A shifter restarted empty on a note already sounding splices a step when the note reaches its output. On a
note from silence the signal rises through it instead. So after a wake the shifter's output is held, unheard,
until it is full (1.5 λ Mono, 2 λ Poly: 18 / 36 ms Mono High / Low, 20 ms Poly at 48 kHz), then faded in over
2 ms. The dry's mix is heard within the 10 ms crossfade. Figures on a held note: un-bypass step 0.0076
(steady 0.0115 – 0.0136), below 20 Hz 0.0030 – 0.0041 (a note from silence 0.010 – 0.020), no overshoot,
within 1 dB of the arp on all along after 2 – 14 ms.

While only silence (peak < −50 dBFS) has come in since reset, the bypass switches at once and a patch lands
at once, structure included. Golem's arrival (a −90 … −60 dBFS floor or a DC, the scene, a note): bypassed,
dormant within the first block; on, worst block 102 – 157 µs (steady median 18 – 95 µs at block 128). With a
−40 dBFS floor, which is heard, it is dormant after 10 ms. The renders with the bypass off are bit-identical
to before (FNV hash of six scenes, the engine change, Beat and Note included).

**What golem-rack must do** (§5.2): add the `arpeggiator` type to the catalogue (§5.1: category `pitch`, the
`harmony` / `key` / `scale` ids and option order of `pitch`) and the engine table; extend `_expand_pitch_harmony`
to it (song key); map the `hold` gesture to a momentary footswitch (like `pitch.bend`), `restart` optionally to a
second; give it the transport (Beat, Pick on Beat), as killswitch has; the step grid (§5.3) is a proposal shared
with gfx-killswitch. Meters `step` (0 – 16) and `note` (0 – 11, 12 none) are read-only outputs.

## Review (Fable 5.2, 2026-12-25)

Review of the whole document, written the same day by Claude Opus 5.5. Read against the code it reuses
(`gfx-killswitch/src/lib.rs`, gfx-dsp `pitch.rs` (`CenteredShifter`), `pv_shift.rs`, `detect.rs`, `onset.rs`,
`transport.rs`, `gfx-pitch/src/lib.rs` and its README's measurements), the golem contract, `presets/README.md`
(`genres.json` checked by script: every genre and sub-genre id is valid, one default per instrument, lengths
within the limits), `visuals/js/golem-pedals.js`, `faces.json`, `glyphs.json`, `groups.json`, `ai.json`, and
the six designs written in parallel. Small numpy checks: the unison law (cos θ + tan(θ/2)·sin θ = 1 at every
mix), `harmony_interval` on every figure (the "In C major on D" column is right), CIE76 distances, YIN's window.
Not re-read: the manuals of §1 (Fractal, Eventide, Meris, Hologram); their tags stand as the design left them.
Every finding below is already applied to the body.

### Verdict

| Verdict | Rivals (in its use) | Main risk |
|---|---|---|
| **Strong, and buildable as written after the fixes.** Every engine it needs is coded and measured; what is new is the clock's order layer, the gate, the path switch and Re-pick. Its field is small and it can lead it | Fractal's Arpeggiator (the only key-aware one: we add the pick restart, gates / ties / glide, Re-pick, a live dry); H9 HarPeggiator (we add editing and the key; it keeps its per-step filter / fuzz layer and its 26 sequences); the Hedra and Quadravox for the "in key" expectation. Not a rival: a chord → arpeggio synth (Enzo), named as phase 2 | **Re-pick's attack through a two-head splice shifter** (G5), then instant step changes on ties (G1). Neither blocks the Sustain pedal: if G5 fails after its fallback, Re-pick ships later as an appended option |

### Errors corrected

1. **A tied run that mixes unison and shifted steps combed, and `align` did not cure it.** The draft sent the whole
   run through the shifter and called the comb against the live dry a limit that `align` removes. Read in
   `CenteredShifter`: at ratio 1 the heads stay wherever the last grain left them (6 – 18 ms), and with
   `set_recentre` they glide back at ≤ 7 ¢ for up to 1.6 s (gfx-pitch's measurement), longer than any step: the
   unison steps of a legato figure (a tied trill, Swoop's first step, any Custom tie from the root) would have been
   hollow or flanging at every `mix` below 100 %, aligned or not. Now a step at 0 st always plays the unison path,
   ties cross between the paths in 6 ms, the shifter is pre-set on its next interval, and `set_recentre` is off
   (§3.1). Bench row "Tied unison" added.
2. **The timing of the Scale decision.** "YIN needs 2 – 3 hops = 5 – 8 ms" is the hop, not the window: `detect.rs`
   compares the last 13.3 ms with a span one period earlier (26.3 ms on Bass), and `NoteTracker` wants two agreeing
   analyses. A new pitch class is confirmed 18 – 30 ms after the pick (35 – 55 ms on Bass). The conclusion survives
   for the built-in figures, for a different reason (their first pc-dependent step comes one step later); a figure
   whose first step is a third or Cascade's +19 scoops by 1 st in its attack when the notes differ. Stated in §3.5, G4
   rewritten to measure both cases.
3. **Why Poly would be slow.** The −17 to −24 dB residue 40 – 120 ms after a change is gfx-pitch's figure for a
   change of the *input* chord. A step changes the *ratio* on the same input: read in `pv_shift.rs`, it is taken at
   the next frame and faded in over 5 ms. The "1/16 at ≤ 140 BPM" recommendation had no ground and is removed;
   the real constraints are the frame jitter (the ratio is now written 7.5 ms early, `edge` ≥ 5 ms in Poly) and the
   player's own chord changes. G6 rewritten (the draft's −15 dB at 60 ms would have passed trivially).
4. **"Instantly" and "1 st / ms" at once.** §3.3 let a tie change pitch instantly and then applied gfx-pitch's slew;
   G1 tested a one-sample jump. A slewed −24 → +24 lasts 48 ms, most of a 1/32 step. Step changes are instant
   (read position continuous; the guard ends the running grains in 1 – 2 ms at the worst jump, computed from the
   head positions); the slew is `shift`'s only. Fallbacks ordered in G1.
5. **Gates that could not be measured.** G1 asked for a residual "vs an ideal shifted reference" ≤ −55 dB and G5 for
   a waveform correlation ≥ 0.9 "with the original attack shifted by the interval": a splice shifter has no phase
   reference (each splice picks its own alignment), and a duration-preserving shift of a 20 ms attack has no unique
   waveform. Both now use what gfx-pitch already measures (the HF burst re the peak, bound −50 dB) and the 1 ms
   envelope.
6. **Re-pick's tap changed at the wrong time.** D_k subtracts λ "so the attack arrives on the boundary", but the tap
   changed at the dip's bottom: the attack would have left the shifter λ late. The shifter's input tap now changes
   λ before the boundary whenever the shifter is silent then; the remaining case (long `length`, fast rate) is
   named (§3.4).
7. **gfx-killswitch does not use `onset::Pick`.** It carries an inline envelope detector without the slope test
   (`onset.rs` says "later gfx-killswitch"). gfx-arp uses `onset::Pick` with killswitch's `sens` mapping; its settings
   are written out (§3.2). The killswitch keeps its copy (its renders must not move).
8. **`trigger` Note restarted twice per picked note** (the pick, then the pitch jump it causes 15 – 40 ms later): a
   same-note hold-off of 60 ms, as gfx-swell's `Strum`. The jump's lag is stated; G3 checks it.
9. **`accent` 0 attenuated every step** by `accent_depth` (no step accented, all "others"). Now gfx-killswitch's
   rule: an empty mask = no accents. "Pattern-owned accents" were mentioned but no figure owns any: said so, and
   `accent_depth` joins the Custom `depends`.
10. **Swoop never sat on its notes**: a glide of one whole step reaches the fifth and the octave at the instant it
    leaves them, then rests. Its glide is half a step.
11. **Rune `#ff2f9a` on the mint body: contrast 2.6 : 1.** Now `#5a0840` (10.3 : 1), still a pitch-family magenta.
12. **Catalogue entry without `harmony`, `key`, `scale`** although `_expand_pitch_harmony` needs them (golem's `pitch`
    entry lists them); added, with `trigger`. `sens` depended on `trigger` = Pick, but Note, Pick on Beat and Re-pick
    use it: the `depends` is dropped.

### Gaps added

- The gate envelope as a formula (§3.3): the step **starts** opening on the boundary (killswitch's opening *ends*
  there), a tied step ignores `length`, a tie into a rest is ignored, the tie flag sits on the outgoing step.
- `repeats` in Ping-pong / Pendulum and under Beat; engaging and `restart` restart the free clock in every mode.
- What is late with the zero-latency report, exactly (§3.6): the pick attack of the two figures that start on a
  shifted step (Down, Cascade), and nothing else.
- The semitone → scale-step table (§3.5), and that the grid should print step names in Scale mode.
- Bench: Bass range tuning (centre 24 ms was never measured: gfx-pitch has no such range), "Tied unison", "Zero
  latency", gfx-killswitch's byte-identity inside G2.
- `stepclock`'s API (§11). Presets all write `trigger`.

### Decisions (they override the body where an older sentence survives)

- **R1. Ids.** `pattern` is gfx-killswitch's firing bitmask (coded, permanent) and gfx-seqfilter's: the arpeggiator's
  mask takes that id (the draft's `gates`), with killswitch's range 1 – 65,535, and the named sequences become
  **`figure`**. Step values are `s1` … `s16` and the playback order is `order` (gfx-seqfilter's forms; the house style
  for numbered ids is short: `g1`, `db8`), options Forward · Reverse · Ping-pong · Random · Pendulum · Walk.
- **R2. Zero latency reported by default: confirmed.** It is the contract's letter (dry and gates at zero delay) and
  has a precedent (gfx-glitch: dry 0, wet 53 ms). gfx-pitch's rule does not transfer: there the wet is the
  instrument at every instant. Reporting 12 ms would not help a live player and would cost the unison steps their
  bit-exact, zero-lag path. `align` stays for recorded takes.
- **R3. `hold`** freezes the sounding step while the clock runs on (gfx-seqfilter's meaning), instead of stopping the
  clock: one meaning for the gesture, and the pattern is in time after a fermata.
- **R4. Semitone-nominal intervals in Scale mode: kept** (question 2). One law with gfx-pitch, octaves safe in
  pentatonics (checked: +12 → 5 steps), and Custom patterns survive a switch between Off and Scale. The cost,
  several semitone values naming one step, is a labelling matter (§3.5).
- **R5. Poly**: chord steps only, Sustain only (question 3: no bench try in v1); Scale falls back on the key
  (question 5: kept; `multipitch`'s 0.4 s confirmation is slower than the steps it would steer).
- **R6. Step changes on ties are instant**; fallbacks in G1 (question 4).

### The gate

Tightened. **Before the plugin**: (1) gfx-dsp `stepclock`, gfx-killswitch moved onto it, byte-identical renders (G2);
(2) G1 on Mono, including the unison ↔ shifted tie; (3) G6 on Poly. **With the plugin**: G3, G4, G5. G5 has a named
fallback (`CenteredShifter::retrigger()`); if it still fails, the plugin ships with `artic` = Sustain only and
Re-pick is appended later (the enum's first option is the default, so nothing moves).

### Cross-cutting

- **Step clock: one module, `gfx_dsp::stepclock`**, API in §11 (`StepClock`, `locate`, `rc`, `StepOrder`). It holds
  the position and the order only; each pedal keeps what a step *does*. gfx-seqfilter's `stepseq` is this module:
  its contour, glide and S&H table stay in its crate (or in its own `nlfilter` neighbour), not in the clock.
  gfx-seqfilter needs nothing more from it: p = `Tick::steps_f`, the LFO phase = p / N, the right channel reads
  `locate` at p + N·φ / 360.
- **What gfx-seqfilter should change to match** (its file is its reviewer's; listed for the coordinator):
  `stepseq` → `stepclock`; `glide` in "% of a step" clashes with gfx-pitch's and gfx-arp's `glide` in ms (same id,
  two units): rename it there (`slew`, or keep ms); `slide`'s bit should sit on the outgoing step, as `ties` here and
  as the 303 does; `restart` is not a gesture in gfx-killswitch (`groups.json` lists `kill` only) nor here.
  Kept different on purpose: `accent_depth` (dB of level here, % of contour there: the unit follows the pedal's
  quantity, as `depth` does); `trigger`'s default (Pick here, Beat there, Engage on the killswitch); `ties` vs
  `slide` (a tie is legato without a glide).
- **No other new gfx-dsp module overlaps**: `nlfilter`, `vowel`, `loudness`, `matched::design_closed` and `body` are
  not clocks; gfx-arp adds `stepclock` only.
- **Hue**: mint `#00ffb0` kept. CIE76: 33.1 from modulation's green (at the suite's floor, lighter by 30 L*), 47 from
  the cab teal, 54 from gfx-glitch, 78 from gfx-seqfilter's chartreuse; 17.5 from gfx-talkbox's draft `#61f2b8`, which
  must move.
- **Step grid** in golem's Designer: one widget now serves three pedals with the same ids (`pattern`, `accent`,
  `steps`, the `step` meter; `s1` … `s16` on two of them).

### Recommendations for Raph

| # | Question | Recommendation |
|---|---|---|
| 6 | Name | **Keep "GoleM FX Arp"**, block type `arpeggiator`. It is what Fractal and players call it; "Sequencer" promises a synth. Say in the help that chords move as a block (Poly) |
| — | The enum's id and printed name | Id **`figure`** (R1). Print **"Pattern"** on the face if "Figure" reads oddly: the id is what the AI and presets use |
| 7 | Masks or 48 bools | **Masks** (killswitch's form, three pedals now); the grid widget is the answer, not 48 parameters |
| 8 | Step grid in the Designer | **Yes, ask golem-rack**: it is now shared by gfx-killswitch, gfx-seqfilter and gfx-arp, and Custom is poor without it |
| 9 | Default `trigger` | **Pick** (kept): always regular, works with no transport, step 1 is the live note. **Pick on Beat** is the better default *if* golem's transport only runs with a backing track (it falls back to Pick when stopped): golem-rack can say. Presets write it either way |
| 10 | Default `mix` | **50 %** (kept): a hand-placed block lets the played note through, and the unison law keeps the level |
| 11 | Chord → arpeggio | **After v1**, as a research item on gfx-organ's `multipitch` + `spectral`; it is the feature the name promises |
| 12 | Hue | **Mint stays**; gfx-talkbox moves |
| — | More figures | Two candidates to append after Custom when presets ask for them: a minor triad for `harmony` Off (0 3 7 12), and one with rests (0 . 12 . 0 12 . 7). Not in v1: Scale mode gives the minor, Custom the rests |

### What remains open

| Point | Owner |
|---|---|
| G1, G5, G6 (the three unmeasured behaviours); the Bass range of `CenteredShifter` | golem-fx at coding (gfx-bench) |
| gfx-seqfilter's alignment (`stepclock`, `glide`'s unit, `slide`'s bit, `restart`) | gfx-seqfilter's reviewer / the coordinator |
| `figure` printed as "Pattern" or "Figure"; default `trigger` | Raph (golem-rack for the transport's behaviour) |
| The step grid, its `widget` key in `groups.json`, step names in Scale mode, `hold` on a footswitch, `song_key` for `arpeggiator` | golem-rack |
| Whether `build-descriptors.py` accepts a group's `widget` key (the body says: pass it through or drop it) | golem-fx at coding |
| The stereo layout's splices (one shifter per channel splice at different moments: image wobble on shifted steps?) | golem-fx at coding: listen; share the splice decision if heard |
| Refs: every preset has `refs` [] (none verified); sourced references can be added later, ids stay | golem-fx |

