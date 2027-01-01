# gfx-upright

> **Status: CODED v0.1.0, 2026-12-25** (Claude Opus 5.5), from the design below (written by Claude Opus 5.5,
> reviewed the same day by Claude Fable 5.2: the Review at the end, whose decisions override the body).
> Displayed **"GoleM FX Upright"**, catalogue name "Upright / Fretless", VST3 class id `GoleMFxUpright01`,
> golem block **`bass-sim`** (Raph, 2026-12-25), category `filter`. Roadmap 0.8, "Plus tard", Basse:
> "simulateur de contrebasse / fretless". **The release of the Upright and Muted models waits for gate 1 on
> Raph's annotated bass takes** (the runner is coded on file paths and was run on golem's three bass DIs);
> the code, the bench and the plugin are done. Measured (details in **As coded**, at the end): §9's rows
> green on synthetic notes (T60 per band within ±15 % on 114 partials, every repeated note re-armed, beats
> 1.00 dB in for 0.98 out); latency 0; gfx-bench check 32 / 32 at 44.1 – 192 kHz; CPU about 0.9 – 1.4 µs /
> sample mono at 48 kHz (over the design's estimate, said below); K table within 0.1 LU of bypass on the
> bass DIs; the 14 presets within −1.6 … +1.0 dB of bypass.
> Figures marked **[P]** come from a small measurement script run on golem's bass DIs for this design
> (§1.5); everything else is a source **[V]**, a manufacturer page **[M]**, a forum opinion **[F]**, an
> inference **[I]**, our calculation **[A]** or unverified **[U]**.

golem's **bass transformer**: a fretted electric bass, played through a clean DI, comes out as

- an **upright / double bass** played pizzicato: steel strings (jazz walking, ballads) or gut strings
  (rockabilly slap, bluegrass, folk): a thump, a short woody note, the body, the string growling on the
  fingerboard when plucked hard;
- a **fretless** bass: no fret clank, a soft "m" attack, then the "wah" of the string grazing the
  fingerboard, and upper mids that sing longer than a fretted roundwound's (roundwound on a hard board,
  or flatwound and dark);
- an **acoustic bass guitar** (a jumbo-sized flat-top body);
- a **foam-muted** bass (the 60s session "thud").

Who uses it: golem's bass lane when a song asks for an upright or a fretless and the player owns a
fretted P / J / MM bass; a guitarist who plays bass parts on a bass. Not an octaver, a synth or an amp.

**Name.** "Upright" is short and says the main use. Alternatives for Raph: "Woodbass", "Defret",
"Upright & Fretless" (catalogue `name` proposed as "Upright / Fretless", `short` "Upright"). The
fretless part could also be its own pedal: argued against in §2.12.

**The idea in one line.** An upright's or a fretless's identity, heard from a DI, is mostly **how each
note's spectrum evolves in time** (fast frequency-dependent decay for the upright; a delayed, sweeping
upper-mid formant and slower upper-mid decay for the fretless), plus, for the upright, a **body that
cannot radiate the lowest fundamentals**. A fixed EQ or IR can do neither. Bass lines are mostly
monophonic, so we can afford what gfx-acoustic could not: **a per-note, time-based envelope per band**,
re-armed by onsets and by pitch changes, and a **pitch-relative moving formant**, both at zero latency.

## 1. State of the art

### 1.1 Hardware and plugins

| Reference | How it works | What we take |
|---|---|---|
| Boss / Roland **Defretter** and **Bass Defretter** (GS-10, GT, GX series, VF-1) [M: [GX-10 Bass Defretter](https://static.roland.com/manuals/gx-10_parameter/en-US/95915403161290635.html); GS-10 and VF-1 manuals via [search](https://www.manualsdir.com/manuals/58472/boss-audio-systems-gs-10.html?page=40)] | Bass version: **Sens** (input sensitivity), **Attack** ("adjusts the attack of the picking sound"), **Tone** ("adjusts the amount of blurring between the notes"), Effect Level, Direct Mix. The guitar version adds **Depth** ("the rate of the harmonics") and **Resonance**. The VF-1 manual: raising Attack "slows the harmonic changes for a more attackless, fretless-like sound" | Fretless = an **envelope-triggered, time-varying harmonic change** plus attack softening, not a static EQ. A sensitivity to set onsets per bass (our `sens`). Their engine is not published [I] |
| Zoom **Defret** (607 Bass: one "intensity" knob; B3: Sense, Tone) [M via [manualslib](https://www.manualslib.com/manual/500476/Zoom-607-Bass.html?page=17), [B3](https://www.manualslib.com/manual/500465/Zoom-B3.html?page=45)] | Same family: an envelope filter voiced as a fretless | Confirms the category; nothing to take beyond Boss |
| Electro-Harmonix **Bass9** (guitar in → bass out) [M via [retailer](https://zzounds.com/item--EHXBASS9)] | A **FRETLESS** mode "emulates both electric and upright fretless basses"; a VIRTUAL mode sets "body density and neck length" | The market treats "upright" and "fretless" as one product family; a guitar-input device, not a bass transformer |
| IK Multimedia **MODO BASS 2** (plugin, MIDI instrument) [V: [MusicRadar](https://musicradar.com/news/modo-bass-2-electric-upright-bass-plugin), [SOS](https://www.soundonsound.com/reviews/ik-multimedia-modo-bass-2)] | **Modal synthesis**, "each string is modeled as a nonlinear resonator"; two **upright** models (Rockabilly for slap, Studio Upright for jazz), two **fretless** models, and "make any bass a fretless". SOS: the uprights are "incredibly authentic-sounding" | The **reference sound** for the listening bench (§5), and the model split we copy: jazz steel vs rockabilly gut, two fretless voicings. It is a MIDI instrument; it never hears a DI |
| EBS Stanley Clarke Acoustic Preamp [V: [MusicRadar review](https://musicradar.com/reviews/ebs-stanley-clarke-acoustic-preamp)] | A preamp **for** uprights (piezo in) | Not a simulator. Its use says an upright on stage is a piezo + mic blend: our `piezo` |
| Fishman Aura Imaging (guitar; see gfx-acoustic §1.1) [V] | Piezo → studio-mic "images" | Same pickup-to-mic idea as our body stage; no electric-bass product found |
| Line 6 Variax bass, Helix [I, not re-checked] | Variax bass used a piezo in the instrument; Helix has no bass-to-upright block | Out of reach (hex / piezo); nothing to take |
| Roland V-Bass, VB-99, Boss SY-1000 in bass mode [U, from memory at review, not re-checked] | Divided (GK) pickup, one signal per string, modelled instruments that include fretless and acoustic / upright basses | The other family that does this job, and the reason it needs a hex pickup: per-string signals. Out of reach on a mono DI |
| Forum workaround (TalkBass) [F: [thread](https://www.talkbass.com/threads/best-model-for-upright-bass-sound.980027/)] | Flatwounds, foam mute, neck pickup, tone rolled off, "a delay with a quick attack" for the bloom | What players do by hand: our Muted model and the decay stage do it on purpose |

**No dedicated "electric bass → upright" pedal was found** (searches 2026-12-25). The field is the
defretter family (an envelope filter), the Bass9 (guitar input), and MIDI instruments.

### 1.2 Literature

- **String-barrier contact makes a time-varying formant.** Chatziioannou & van Walstijn, "Energy
  conserving schemes for the simulation of musical instrument contact dynamics", *J. Sound Vib.* 339
  (2015) 262–279 ([arXiv:1501.01493](https://arxiv.org/abs/1501.01493)) [V, read]: with a barrier (a
  tanpura bridge, "a fretless string instrument") "all modes are excited, and the precursor can be
  observed as a **formant region with a spectral centroid that varies over time**. That is, at first
  the formant frequency **decays**, then from around t = 120 ms to 450 ms it stays approximately
  constant, followed by a period of slower decay", in agreement with Valette's measured nut forces.
  The string "is 'fed' with high-frequency components by the nonlinear interaction".
  - **Our reading [I]**: a fretless string stopped by a finger on a hard, smooth board grazes the board
    near the stopping point. That is a distributed barrier of the same kind; the "mwah" is that
    formant. It explains the three things players report: the "wah" comes **after** a soft attack, it
    **sweeps down**, and the **upper mids sustain** (energy is pumped up from the low modes).
  - Bilbao & Torin, "Numerical simulation of string/barrier collisions: the fretboard" (DAFx-14) and
    "Numerical modeling and sound synthesis for articulated string/fretboard interactions", *JAES* 2015
    ([AES](https://www.aes.org/e-lib/browse.cfm?elib=17639)) [V, abstract]: finite-difference
    distributed collisions on a fretboard; fretted, not fretless.
  - Issanchou, Bilbao, Le Carrou, Touzé, Doaré, "String/frets contacts in the electric bass sound:
    simulations and experiments", ISMA 2017 ([pdf](https://perso.ensta-paris.fr/~touze/PDF/ISMA_2017_paper_15.pdf))
    and *Applied Acoustics* 2018 [V, abstract]: modal string with a regularised contact force against
    frets, checked against experiments (slap, pop). The **fretted** contact we remove (fret clank, §2.4).
  - Siddiq, "A physical model of the nonlinear sitar string", *Archives of Acoustics* 2012
    ([pdf](https://journals.pan.pl//Content/101574/PDF/10_paper.pdf)) [V, abstract]: bridge as an
    obstacle, waveguide model "satisfying… very fast".
  - **No paper on the fretless bass "mwah" itself was found** [searched]. Simulating the contact
    physically needs the string's own displacement, which a DI does not give (§2.12). We reproduce its
    **audible signature** (delayed, down-sweeping, pitch-relative formant; upper-mid sustain) with a
    parametric engine.
- **Double-bass body.** Askenfelt, "Eigenmodes and tone quality of the double bass", KTH STL-QPSR 1982,
  and his chapter "Double bass" in Rossing (ed.), *The Science of String Instruments*, Springer 2010
  ([chapter](https://link.springer.com/chapter/10.1007/978-1-4419-7110-4_15)) [U: not read, the numbers
  below come from secondary sources]:
  - **Helmholtz (A0) resonance at about 60 Hz, and the bass "radiates poorly below 100 Hz, in particular
    below its Helmholtz resonance"**: Guettler, Buen, Askenfelt, "An in-depth analysis of the double
    bass – stage floor contact", IOA proceedings ([pdf](https://www.ioa.org.uk/system/files/proceedings/k_guettler_a_buen_a_askenfelt_an_in-depth_analysis_of_the_double_bass-stage_floor_contact.pdf))
    [U: a search summary only. At review the link answered 404; a second search confirmed the sentence
    "radiates poorly, i.e. below 100 Hz" and no figure for A0].
  - **Main top-plate resonance T1 ≈ 110 Hz** (violin 460 Hz, cello 219 Hz): A. Brown, double-bass
    dissertation, 2004 ([pdf](https://doublebassblog.org/downloads/2004_Brown_WEB_Dissertation.pdf))
    [U: a search summary only; the file moved (404 at review); the summary found again gives the violin's
    460 Hz, not the bass figure].
  - **So 60 Hz and 110 Hz are unverified starting values**, plausible (they sit where the textbook picture
    puts them, an octave and a fifth under the cello's) and harmless: they are two rows of a voicing
    table that `size` moves by ±40 %, and the phase-2 measurement replaces them.
  - **Consequence [A]**: on an upright, E1 (41 Hz), A1 (55 Hz) and D2 (73 Hz) are heard mostly through
    their 2nd – 4th harmonics; an electric bass DI has strong fundamentals. A body model must **roll the
    fundamentals off**, which is the opposite of what a "make it woody" EQ does.
- **Pizzicato decay.** No measured T60 table for gut vs steel double-bass pizzicato was found
  (searched; a UniBw 2000 report on bass strings has a section on partial decay, contents not
  accessible) [U]. Wolfe's group measured torsional Q of gut vs steel bass strings (ISMA 2010
  [pdf](https://www.phys.unsw.edu.au/jw/reprints/WollmanISMA2010.pdf)) [V, abstract]. **The decay
  targets of §2.6 are therefore voicings to be set by ear and against reference recordings** (§5), not
  measurements. Stated as such everywhere.
- **Commuted / modal body** (Smith; Rau, Abel, Smith DAFx-18, "88 modes on an upright bass"): see
  gfx-acoustic §1.2 [V there]. Rau's upright data are not licensed for reuse (gfx-acoustic §7.8).
- **Plucking position [A].** A string plucked at a fraction β of its length has partial forces at the
  bridge ∝ sin(nπβ) / (n β (1 − β)). Electric fingerstyle plucks at β ≈ 0.12 – 0.17 (100 – 150 mm on
  864 mm) [U]; an upright is plucked near the end of the fingerboard, β ≈ 0.2 – 0.3 [U]. Averaged over
  the comb, the upright pluck is **+0.6 dB on the fundamental and −3.9 dB above the 4th harmonic**
  (β 0.14 → 0.25; per partial +0.6, −1.6, −6.6 dB for n = 1, 2, 3, then the comb; the envelope ratio is
  0.14 · 0.86 / (0.25 · 0.75) = −3.85 dB [recomputed at review: the draft's +1.2 dB was wrong]): a
  −4.5 dB first-order shelf, centre ≈ 150 Hz on the mean open string (§2.3).

### 1.3 What players say (forums) [F]

- Upright from electric: "flats, foam mute, neck pickup, tone off" is the standard trick; it gets the
  thud and short note but "not the wood" or "the growl" [F, TalkBass].
- Defretters: "a gimmick on fast lines", "OK on slow melodic lines" [F, general reputation, not
  sourced]. The fretless effect lives on held notes; fast lines cannot show a 100 ms bloom.
- Real fretless: "mwah" is strongest with **roundwounds on an epoxy or ebony board, bridge pickup
  soloed, mids up**; flatwounds give a darker, cello-like singing tone [F]. The player's slides and
  vibrato are half of the fretless sound [F]: we cannot invent them (§2.12).

### 1.4 What we conclude

1. **One engine, several voicings** (models): a per-note **band envelope** (shorten for upright, gut,
   muted; lengthen the upper mids for fretless), an **attack shaper** (thump, clank removal), a
   **growl / mwah formant** that is pitch-relative and level-driven, and for the acoustic models
   gfx-acoustic's **source + body** chain with an upright body that rolls off the fundamentals.
2. **Time-based, not level-slope, decay** (§2.6): gfx-acoustic's "k dB per dB of fall" deepens slow
   beats by (1 + k); the targets of §2.6 need k ≈ 5 – 23 (Upright), 11 – 49 (Gut), 22 – 74 (Muted), which
   would turn a 1 dB wobble into 6 – 75 dB. A gain
   that is a function of **time since the note began** leaves level wobble alone.
3. **Pitch tracking is used for control only** (formant centre, legato re-arm), never on the audio
   path: zero latency, and a tracking failure leaves the formant on the last note's pitch (§2.2), not
   a glitch.
4. **Honest limits** (§2.12): no slides, no fretless intonation, no arco, no real fingerboard
   contact; the comb of the electric's own pluck and pickup positions cannot be undone, only averaged.

### 1.5 golem's bass DI, measured [P]

`~/golem/library/di-refs/bass/sustain.flac` (48 kHz, held notes), 4th-order band-passes, 40 ms sliding
maximum, line fit from 50 ms after each onset to the next rise (script `decay.py`, scratch):

| Band | 30 – 120 Hz | 120 – 400 Hz | 400 – 1,500 Hz | 1.5 – 5 kHz |
|---|---|---|---|---|
| Decay slope (dB/s), per note | −2.9 … −4.8 | −2.9 … −8.3 | −9.8 … −36 (first 0.5 s), then ≈ −10 … −14 | −4.8 … −19 |
| T60 | **12 – 21 s** | **7 – 21 s** | **3 – 6 s** (1.7 s in the first 0.5 s) | **3 – 12 s** |

`finger.flac` is played with left-hand muting: its notes stop by the player's hand (slopes of −40 to
−130 dB/s at the mute). So the shaper must multiply into the player's own mutes, never fight them.

## 2. Design

### 2.1 Signal path

```
DI ─┬─▶ CONTROL (side chain, §2.2): onsets (Pick, Flux), YIN f0 + confidence, phrase level, state
    │
    ├─▶ SOURCE (§2.3, acoustic models only): EMF inverse ▶ position shelf ▶ pluck shelf ▶ string tilt
    │        (Fretless, Fretless Flat, Muted: identity)
    ▼
  ATTACK (§2.4): transient share ▶ HF attack shelf (clank / click) + LF thump shelf
    ▼
  GROWL (§2.5): pitch-relative moving peak, gain from pluck strength × bloom × note level
    ▼
  NOTE SHAPER (§2.6): crossover Tree, 4 bands, per-band gain g_b(t since the note began)
    ▼
  BODY (§2.7, acoustic models): upright / acoustic-bass modal bank + high-band FIR; + piezo voice
    ▼                           + SLAP layer (§2.8, onset-triggered click, any model)
  low_cut ▶ comp ▶ × K(model) × level
    ▼
  MIX: out = (1 − m) · dry' + m · wet, dry' = DI through the Tree's all-pass twin while the Tree runs
```

All at the host rate, no oversampling: the only nonlinear elements are slow gains (shaper, comp,
attack shares) and a filter whose coefficients move every 16 samples. Zero reported latency (§2.10).

### 2.2 Control side chain (shared by every stage)

All from the DI, before any processing, so a stage never hears its own effect.

- **Phrase and note levels**: gfx-dsp `onset::Level` (note level, phrase level, floor) on the full band.
  The floor: `floor` (−90 … −40 dBFS, default −70) with 6 dB hysteresis.
- **Picks**: gfx-dsp `onset::Pick`, fed an **external level** in dB: a peak envelope of the DI
  high-passed at **250 Hz** (Butterworth 2nd order). Its own 1.5 kHz envelope is a guitar choice: a
  flatwound bass through a neck pickup has little above 1.5 kHz [I]. Rise threshold from `sens`
  (`Pick::rise_for(sens / 100)`), refractory 40 ms (a bass note is never re-picked faster than 25 Hz [A]).
  - The level fed to `Pick::detect`: |HP(x)| through `envelope::SlidingMax` over the window W of §2.6
    (one period of the lowest note: it rises at once and has no per-period ripple, gfx-ducker's way),
    in dB. `PickSettings`: `slope_ms` 3, `hold_ms` 1000 / `low_note` clamped to `Pick::MAX_HOLD_MS`
    (24 ms at E1, 32 ms at B0), `refractory_ms` 40.
  - `above_floor`: the full-band note level above `Level::floor_db(36, floor)` (36 dB under the phrase
    [U, bench]: a string squeak or a finger landing far under the playing level is not a pluck).
- **Legato (hammer-ons, pull-offs, slides that land on a new note)**: two detectors, either re-arms:
  - gfx-dsp `onset::Flux` (16-band shape flux against the phrase level; `delta_for(legato / 100)`), the
    fast one (8 ms + the band's envelope). **It hears new energy, not a new pitch** (review, [P] on a
    port of the code): its bands are 5 semitones wide and each is compared with its neighbours' recent
    maximum, which is what makes it vibrato-proof. A 2-semitone change with no level rise fires it in
    0 of 96 trials (and a fourth in 0 of 48); the same change 6 dB louder in 15 of 16; an octave in 7 of 8. So it catches the
    hammer-on that taps the string, and it is on trial in the gate (§2.11): dropped if it adds nothing
    to the picks, the band rule of §2.6 and YIN;
  - YIN (`detect::PitchDetector`, decimated to ≈ 6 kHz by this crate's own low-pass and decimator, then
    `prepare_decimated` / `push_decimated`, hop 32 = 5.3 ms, range `low_note` × 0.9 to 500 Hz,
    harmonic lock on, `set_floor` = `floor`) through `onset::PitchJump::feed` (gfx-sustainer's rules: a
    jump of ≥ 70 ¢ from the reference, confirmed by two readings within 25 ¢; octaves, twelfths and
    double octaves re-anchor without firing, so **an octave hammer-on never fires it**). The slow, sure
    one. Its window is one period of the range's lowest note and a reading needs the window plus one
    period of the new note: **40 – 58 ms after the change** [P, review: medians 53 ms at E1, 47 ms at A1,
    41 ms at E2, 40 ms at A2; the draft's "25 – 50 ms at E1" and its 25 ms target at A2 were not
    reachable].
  - **`PitchJump` needs two of its times scaled to the bass window** (review, [P]): `CHANGE_MAX_MS`
    (40) and `SILENT_MS` (30) are guitar constants (a 13 ms window). With the 27 ms window of an E1 range
    the garbled readings of a change outlast both, the reference is dropped and the jump is lost: as
    coded it fires on 1 of 12 two-semitone steps from E1, 5 of 12 from A1, 10 of 12 from E2, 12 of 12
    from A2; with both times lengthened by 1.5 windows (40 → 80 ms, 30 → 70 ms at 37 Hz) 12 of 12
    everywhere in range. gfx-dsp change: `PitchJump::set_times(change_max_ms, silent_ms)`, the defaults
    being today's constants (gfx-swell, gfx-sustainer and gfx-polysynth render byte-identical; null row).
    This crate sets 40 + 1500 / f_min and 30 + 1500 / f_min ms, f_min = 0.9 × `low_note`.
  - `legato` (0 – 100 %, gfx-swell's id and law): `PitchJump::clarity_for(legato / 100)` and
    `Flux::delta_for(legato / 100)`; **0 = off** (then only picks and the band rule re-arm: a hammer-on
    keeps the previous note's decay, which is what the instrument itself does, §2.6).
- **f0 for the growl**: the last **confident** YIN reading (voiced, CMNDF dip ≤ 0.15, i.e. clarity
  ≥ 0.85 [U, bench]), **held** between confident readings and through every event, and followed in
  log-frequency by a 20 ms one-pole. No blend with a fixed frequency while a note sounds (the draft's
  c · f0 + (1 − c) · f_ref made the centre wander between two unrelated frequencies as the confidence
  flickered in a tail). Before the first confident reading after `reset`, and after 2 s without one,
  f0 = f_ref (110 Hz), reached through the same 20 ms glide.
  - What the hold costs [P, review, golem's three DIs, a crude segmentation, no annotations]: a
    confident reading of a **new** pitch arrives 26 – 59 ms after the pluck (0 – 18 ms when the note
    repeats the previous pitch); before it, about half of the notes give one to ten voiced readings
    more than 50 ¢ off (the previous note still in the window). No octave or twelfth error was seen on
    these takes. So for the first 30 – 60 ms of a note the formant sits on the **previous** note's
    pitch: nothing for the fretless (its bloom takes 80 – 100 ms), an error of the interval just played
    for the Upright's attack growl (τ_b 5 ms; a second or a third in a walking line, under a formant of
    Q 2).
- **Events**: an onset event E = (time, kind ∈ {pick, legato}, strength s). Strength
  s = clamp((L_peak − L_phrase + 12) / 12, 0.25, 1): a pluck 12 dB under the phrase level counts a
  quarter, one at the phrase level counts fully [A]. Level-independent by construction (relative to
  the phrase). L_peak is the note level's running maximum over the **10 ms after the event** (the level
  has not peaked when the pick fires): s starts from the value at the event and only rises during those
  10 ms; a legato event takes L_peak = the note level at the event.
- **`state`** meter: 0 silent (below floor) · 1 attack / hold · 2 decay (shaper acting) · 3 lengthened
  (fretless upper-mid boost acting).

### 2.3 Source (Upright, Gut Upright, Acoustic Bass)

The acoustic models need an estimate of the **bridge force** F̂, which drives an upright's body, from a
magnetic pickup that senses **string velocity at the pickup** (gfx-acoustic §2.1 – 2.2, the same
physics; for Fretless, Fretless Flat and Muted the electric's own pickup sound is the right source and
this stage is the identity).

- **EMF inverse**: gfx-dsp `pickup`, gfx-acoustic's band-limited inverse (poles at min(12 kHz, 3 ×
  resonance)). Bass pickups resonate low (≈ 2 – 5 kHz [U]) but the DI has little energy up there; the
  stage matters less than on guitar. `pickup` keeps gfx-acoustic's id and list (Single Coil = J-type,
  Humbucker = P split-coil or MM, P-90, Active, Piezo). The pickup values are guitar values [U]: a bass
  set (`pickup` values per option when the lane is a bass) is an open question (§10); `top` trims.
- **Position shelf** to the bridge force: (s + ω_x) / (s + ω_0), normalised to 0 dB above ω_x, with
  ω_x = c / (√2 · x_p) (gfx-acoustic §2.2, reviewed) and ω_0 = 2π · 25 Hz bounding the integrator.
  Bass values [A]: 864 mm scale, geometric mean of the open E A D G = 63.6 Hz, c = 2 · 0.864 · 63.6 =
  110 m/s. **Computed in this crate** (`BASS_STRING_SPEED` = 109.9 m/s, f_x = c / (2 √2 π x_p)): gfx-dsp
  `pickup::position_corner_hz` is built on the guitar's `STRING_SPEED` and is not touched. The section
  itself is gfx-dsp `body::FirstOrder::new(f_x, 25, fs)` (moved with the body engine, §2.7):

  | `pickup_pos` | x_p [U] | Corner f_x | Gain at 41 Hz / 110 Hz re HF |
  |---|---|---|---|
  | Neck (P, J neck) | 140 mm | 88 Hz | +6.1 dB / +1.9 dB |
  | Middle (MM) | 95 mm | 130 Hz | +9.1 dB / +3.6 dB |
  | Bridge (J bridge) | 42 mm | 294 Hz | +15.8 dB / +8.9 dB |
  | Neck + Middle, Middle + Bridge, Neck + Bridge | the mean of the two x_p, as gfx-acoustic's `POSITION_X`: 117.5, 68.5, 91 mm | 105, 181, 136 Hz | — |

  The three x_p are unverified [U]: the Bridge figure is the guitar's, and a J bridge pickup and a
  StingRay's sit further from the saddles on the basses the reviewer remembers (about 55 – 65 mm and
  75 – 85 mm, also unverified). To be measured on Raph's basses before the table is frozen (golem writes
  the option; the table is ours).

  The upright's real force reference has no pickup comb at all; a mono DI keeps the electric's comb
  (per string, not invertible). Only the average is corrected.
- **Pluck shelf** (§1.2): first order, +0.6 dB below and −3.9 dB above (−4.5 dB in all), centre 150 Hz
  [A]; per model on or off (Upright, Gut Upright: on; Acoustic Bass: off, a guitar-style pluck).
- **Acoustic Bass: the reference is not the bridge force.** gfx-acoustic's Jumbo table is fitted to F̂ =
  the EMF of a single coil in the sound hole (its §2.7; `force_like` false), so for this model the
  position shelf is R(s) = (s + ω_x) / (s + ω_s) with f_s = 46 Hz (the sound-hole reference of a guitar,
  200 mm on 648 mm, carried to the bass scale: 267 mm at 110 m/s) [A], in place of the 25 Hz bound. Fed
  the bridge force, the Jumbo table would gain up to 5 dB under 46 Hz that it was never voiced with.
  The upright table (§2.7) is written for the bridge force and takes the shelf above as it is; no D⁻¹
  runs in either body (`force_like` false in both tables).
- **String tilt** (the model's own): Gut Upright −4 dB high shelf at 1.2 kHz (gut and flats); Upright 0.
- **`top`**: relative (50 % = the model's own), ±10 dB high shelf at 2.5 kHz on F̂ (gfx-acoustic's id and
  law): the trim for a wrong pickup guess and for string brightness.

### 2.4 Attack shaper

Fretted notes start with a **clank** (string against frets and the metal termination, 2 – 5 kHz [I]);
an upright pizz starts with a **thump** (the finger's low displacement pulse and the body's first
cycle [I]) and, on gut, a click.

- Detector: gfx-dsp `transient` (gfx-transient's differential detector: floor 48 dB under the phrase,
  attack pair E_f vs E_s, law share(D)), on the DI through `sidechain` with the 250 Hz high-pass of §2.2.
  Level-independent above the floor (gfx-transient's measured property).
- Two shelves driven by the attack share a(t) ∈ [0, 1] (gfx-transient §2.5's per-sample TPT one-pole
  shelf, `svf::OnePoleTpt`):
  - **HF attack**: high shelf at **1.2 kHz**, gain a(t) · A_hi dB;
  - **Thump**: low shelf at **180 Hz**, gain a(t) · A_lo dB.
- Model values (voicing [U]): Upright A_hi −6, A_lo +3; Gut Upright −3 (the gut click stays), +4;
  Fretless −9, 0; Fretless Flat −10, 0; Acoustic Bass −2, +1; Muted −8, +3.
- `attack`: **relative**, 0 % = no shaping (the DI's attack), 50 % = the model's, 100 % = twice
  (A × attack / 50, clamped to ±18 dB).
- The attack share falls within ≈ 20 – 40 ms on a bass pluck [I, gfx-transient's attack times]: the
  shaper and the growl's bloom do not overlap much by design.

### 2.5 Growl / mwah: the moving formant

One engine for the upright's **growl** (string against the fingerboard on a hard pluck: fast, low) and
the fretless's **mwah** (string grazing the board near the finger: delayed, higher, sweeping down).

- **Filter**: a TPT SVF peak, y = x + (A − 1) · bp_norm(x), with gfx-dsp `svf` (`tan_fast`,
  coefficients every 16 samples, ramped). Q_g per model (2 – 3: a vowel-wide formant, not a wah's
  Q 5+).
- **Centre**: f_c(t) = h(t) · f0, f0 the held, glided reading of §2.2 (f_ref = 110 Hz, A2, before any
  confident reading [A, the middle of a bass line's register]), clamped to 200 Hz – min(6 kHz, 0.4 fs).
  The clamp is part of the voicing: with h_end = 3 the Upright's formant lands on the 200 Hz bound for
  every note up to C2 (3 f0 < 200 Hz: the E string's first eight frets), so down there its growl sweeps
  from 6 f0 to a fixed 200 Hz; the Fretless (h_end 5) stays pitch-relative from E1 up (206 Hz).
  - h(t) = h_end + (h_start − h_end) · e^(−(t − t_E) / τ_h): a **harmonic number** that falls after each
    event (the formant that "first decays, then stays", §1.2). `growl_pitch` multiplies h by
    2^((p − 50) / 50) (±1 octave); `growl_speed` multiplies τ_h by 4^((50 − s) / 50) (×4 … ×¼).
  - **Pitch-relative is the bet**: the contact region is a fraction of the string, so its formant should
    scale with the note [I]. A fixed-Hz formant puts the mwah on the 20th harmonic of an E1 and on the
    3rd of an A3. The prototype gate decides it (§2.11): if fixed-Hz wins the blind test, f0 is pinned
    to f_ref and YIN is used only for legato.
- **Gain** G(t) dB = G_m · (growl / 50) · s · b(t) · v(t):
  - s: the event's pluck strength (§2.2): **harder plucks growl more** (the contact needs amplitude);
  - b(t) = 1 − e^(−(t − t_E) / τ_b): the **bloom** ("m" then "wah"); τ_b ≈ 5 ms for the upright (growl is
    on the attack), 60 – 120 ms for the fretless;
  - v(t) = clamp((L_note(t) − L_phrase + 30) / 24, 0, 1): the formant **fades as the note decays** (the
    string stops reaching the board) [I]. Relative to the phrase level: the same at any input level.
  - `growl` 0 % = the peak at 0 dB: the stage is bypassed (crossfaded over 20 ms), bit-exact.
- **Model values** (voicing [U]; the first guesses for the bench):

  | Model | h_start → h_end | τ_h | τ_b | G_m | Q_g |
  |---|---|---|---|---|---|
  | Upright | 6 → 3 | 150 ms | 5 ms | +6 dB | 2 |
  | Gut Upright | 5 → 2.5 | 100 ms | 5 ms | +4 dB | 2 |
  | Fretless | 12 → 5 | 300 ms | 80 ms | +8 dB | 2.5 |
  | Fretless Flat | 8 → 4 | 350 ms | 100 ms | +4 dB | 2.5 |
  | Acoustic Bass | — | — | — | 0 (none) | — |
  | Muted | — | — | — | 0 (none) | — |

  With G_m = 0 (Acoustic Bass, Muted) the model has no growl and `growl` is inert; greying it needs a
  `depends` on a list of `model` options (open question §10).
- **Alternative under test (prototype only)**: a pitch-synchronous feedforward comb x + g · x(t − T0 / h)
  (peaks on every h-th harmonic, the jawari's "buzz" family). Richer, but its notches fall between
  harmonics and it needs f0 on the audio path (a wrong f0 is a wrong comb). Benched against the peak.

### 2.6 Note shaper: per-band decay, time-based

- **Bands**: gfx-dsp `crossover::Tree`, 4 bands, LR4 at **150 Hz, 500 Hz, 1.6 kHz**, with all-pass
  compensation (the sum is an all-pass when every gain is 0 dB). Bass-scaled from gfx-acoustic's 250 /
  1 k / 4 k.
- **Band detector** e_b (dB): `envelope::SlidingMax` over W = clamp(1.2 / `low_note`, 15 ms, 45 ms)
  (29 ms at E1 41.2 Hz, 39 ms at B0 30.9 Hz: one period of the lowest note, gfx-acoustic's review
  lesson), then 40 ms release smoothing. Used only for the floor and the band re-arm, never as the law.
- **The law**, as the state it is coded in: per band a reduction r_b (dB; the band's gain is −r_b) and
  a hold timer. While the timer runs r_b stays; after it, **dr_b / dt = ρ_b**. From a re-arm at t_E:

  g_b(t) = − ρ_b · max(0, t − t_E − hold_b)   [dB]

- **Re-arm**, three ways (review: the draft had the first and a 6 dB switch for the third):
  - a **pick** event: r_b → 0 in every band along the 3 ms raised cosine below, timers restarted;
  - a **legato** event (pitch, flux): r_b → 0 in every band over **20 ms**, timers restarted. It comes
    40 – 58 ms into the note (§2.2): a 3 ms return of 20 dB at that point is a second attack; over 20 ms
    it is a swell under the note. Its audibility is a gate row (§2.11);
  - the **band rule**, with no event: Δ_b = e_b minus its minimum over the last 30 ms;
    r_b ← r_b · (1 − clamp((Δ_b − 2) / 4, 0, 1)), the timer restarted at Δ_b ≥ 6 dB. New energy in a
    band re-opens it in proportion (nothing under 2 dB: a beat; all of it at 6 dB): a double stop,
    another string, a hammer-on that taps. gfx-acoustic's coded rule, with a dead zone.

  - ρ_b > 0 shortens, ρ_b < 0 lengthens; ρ_b = ρ_model,b · `decay` / 50 (`decay` relative: 0 % = off,
    bit-exact through a 20 ms crossfade that also bypasses the Tree and the dry's twin; 50 % = the
    model's; 100 % = twice).
  - The output's decay rate is the DI's own plus ρ_b: **a player's mute stays a mute**, faster.
  - **Why time and not level**: gfx-acoustic's law (r grows k dB per dB of fall) multiplies every level
    wobble by (1 + k). The targets below divide the DI's T60 (§1.5) by 5.6 – 24 for the Upright, 12 – 50
    for the Gut Upright, 23 – 75 for Muted, i.e. k = 5 – 74: a 2 Hz beat of 1 dB would become 6 – 75 dB.
    The time law adds a ramp in dB, which leaves beats, vibrato and the player's dynamics exactly as on
    the DI [A].
  - Its weakness: a note that is **not** re-armed inherits the previous note's decay.
    - A legato note with no new energy (a pull-off, a slide, a soft hammer-on) that the pitch detector
      misses, or with `legato` at 0: it continues the decay under way. **That is what an upright or a
      foam-muted string does** (a hammer-on adds no pluck; the string goes on dying), so the miss is a
      weak note in character, not a wrong one. It is not what the player of an electric expects: hence
      the legato re-arm, on by default, and its bench rows.
    - A **pick** that is missed is the real fault: a plucked note 20 – 48 dB down. The pick detector's
      miss rate is the first number of the gate (§2.11).
    - The dual fault: a **false pick** (a squeak, a finger landing) returns a tail the shaper had
      removed, at its DI level. The floor of §2.2 and the gate's count are its guards.
- **Bounds and smoothing**:
  - shortening capped at **48 dB** (`DEPTH_CAP_DB`, one constant: the gate's fallback lowers it,
    §2.11); below `floor` + 6 dB the gain is held (no hunting in hiss);
  - lengthening capped at **+9 dB** and only while e_b + g_b stays ≥ 12 dB above the floor
    (gfx-transient §2.4's floor bound): it can never lift hiss;
  - on a pick the gain returns to 0 dB along a **3 ms** raised cosine (an instant step on a 40 Hz band
    clicks [I]; 3 ms sits under the new attack); 20 ms on a legato event (above);
  - the law runs every 8 samples, the gain is ramped linearly in between (gfx-acoustic's rule).
- **Old tails**: a re-arm brings every band back to 0 dB, so another string still ringing on the DI
  (an open string, a note not muted) returns at its DI level under the new note: the string the shaper
  had taken 30 dB down is back where the DI has it. Bass players mute their strings, and the new note's
  attack masks the return, but it is the time law's known artefact and **it has no fix with one gain per
  band** (review): the draft's fallback, a partial re-arm by min(r_b, Δ_b + 6 dB), cannot tell that
  string from **the same note plucked again at the same level**, whose low bands rise by 0 – 3 dB on a
  DI that sustains 12 – 21 s, and which must re-arm fully. Repeated notes are every bass line; an
  unmuted open string is a playing fault. So picks re-arm fully, the partial re-arm is not built, and
  the limit is stated (§2.12). The bench reports the return in dB (§9), it does not pass or fail it.
- **Model targets** (output T60 per band, DI's own decay included; voicings to be set by ear [U]).
  ρ_model,b = 60 / T60_target,b − 60 / T60_DI,b with the DI figures of §1.5 (14 / 10 / 4.5 / 6 s):

  | Model | hold | T60 < 150 Hz | 150 – 500 Hz | 500 – 1.6 k | > 1.6 kHz | ρ (dB/s) |
  |---|---|---|---|---|---|---|
  | Upright (steel, jazz) | 40 ms | 2.5 s | 1.2 s | 0.5 s | 0.25 s | 19.7 / 44 / 107 / 230 |
  | Gut Upright | 30 ms | 1.2 s | 0.6 s | 0.25 s | 0.12 s | 45.7 / 94 / 227 / 490 |
  | Fretless | 60 ms | 10 s | 10 s | 7 s | 6 s | 1.7 / 0 / −4.8 / 0 |
  | Fretless Flat | 60 ms | 10 s | 8 s | 6 s | 3 s | 1.7 / 1.5 / −3.3 / 10 |
  | Acoustic Bass | 30 ms | 4 s | 2 s | 1 s | 0.5 s | 10.7 / 24 / 47 / 110 |
  | Muted | 15 ms | 0.6 s | 0.3 s | 0.15 s | 0.08 s | 96 / 194 / 387 / 740 |

  The fretless lengthening (−4.8 dB/s in the 500 – 1.6 k band) reaches its +9 dB cap after ≈ 1.9 s: the
  singing upper mids of a held fretless note, bounded.

### 2.7 Body (Upright, Gut Upright, Acoustic Bass)

- **Engine**: gfx-acoustic's body (≤ 48 TPT modes with two gains per mode, + one blended high-band
  FIR, `size` by mode scaling, model crossfade), **moved to gfx-dsp as `body`** with a byte-identical
  null on gfx-acoustic's renders (gfx-dsp's rule: a module moves once two crates use it). Here one
  "mic" position only (no `mic` control: an upright is miked at the f-holes / bridge height by
  convention [I]): the table's three mic slots carry the same gains and kernel and the engine runs at
  mic 0.5.
  - **What the move is, in the code** (review; `gfx-acoustic/src/body.rs`): not a cut and paste. `Body`
    reads the crate's static `BODIES[model]` in `load`, `set_coefs`, `set_gains` and `blend_into`, and
    `Kernels::build` reads `data/bodies.f32` through `include_bytes!`. In gfx-dsp:
    `body::{Mode, BodyData, FirstOrder, d_inverse, d_forward, Kernels, Body, mic_pair, blend_scale, CTL,
    FIR_LEN, MAX_MODES}`; `Body` keeps a `&'static BodyData` given to `load(&'static BodyData,
    &[Vec<f32>; 3], mic, size)` in place of the index; `Kernels::build(fs, &[[Vec<f32>; 3]])` takes the
    48 kHz kernels from the caller. The tables, `kernel_48k` and `data/bodies.f32` stay in gfx-acoustic
    (public: this crate reads `BODIES[1]`, the Jumbo, and its kernels); `tools/body_fit.py` writes
    `use gfx_dsp::body::{BodyData, Mode}`. The arithmetic is untouched, so the null can be strict;
    conditions: gfx-acoustic's renders byte-identical, its bench 28 / 28, **its CPU within 3 %** (a
    reference in place of a static index in the per-sample loop can pass the null and cost time:
    gfx-organ's review, change 9). One commit, before any code of this crate.
  - **Not a duplicate of gfx-dsp `modal`** (gfx-morph's bank: one gain per mode, morphing between two
    lists, one output). `body` has two gains per mode and per mic, two output channels on shared
    states, the mic blend and the FIR; rebuilding it on `modal` would not be byte-identical. Both stay,
    and each module's header says which is which. `modal::edge_fade` is not used here: the body engine
    clamps a mode at 0.45 fs, and no upright mode goes above 1.5 kHz at `size` 70 %.
  - **Piezo voice**: not in the engine (it lives in gfx-acoustic's `lib.rs`); written here, ten lines:
    the bridge force F̂ of §2.3 (it is the force already: no D⁻¹) through a +4 dB bell at 2 kHz, Q 1.2
    (gfx-acoustic's [U]), added as (mic + p · piezo) / √(1 + p²), p = `piezo` / 100 × a level-match
    constant measured on the bench. It does not pass the radiation high-pass: a bridge piezo has the
    fundamentals the miked body lacks, which is why players blend it.
- **Upright body v1: parametric** (no licensed measurement exists, §1.2):
  - A0 **60 Hz**, Q 12; T1 **110 Hz**, Q 20 (both frequencies unverified, §1.2; the Qs [U]); then 12
    modes [U] at 135 … 1,050 Hz, gains alternating in sign. **The table, explicit** (review: the draft
    gave no gains, and "seeded" for a table that must be the same on every build). f Hz, Q, peak gain
    in dB re T1, sign; band-pass outputs only (unity at the peak, as gfx-acoustic's parametric tables),
    low-pass gains 0:

    | f | 60 | 110 | 135 | 180 | 230 | 290 | 340 | 410 | 480 | 560 | 650 | 760 | 900 | 1,050 |
    |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    | Q | 12 | 20 | 15 | 16 | 18 | 19 | 20 | 22 | 23 | 24 | 26 | 27 | 28 | 30 |
    | dB | −4 | 0 | −6 | −5 | −7 | −8 | −10 | −9 | −11 | −11 | −12 | −13 | −14 | −15 |
    | sign | + | − | + | − | + | − | + | − | + | − | + | − | + | − |

    First guesses for the ear [U]. Then the whole body is scaled so that its mean power over the third
    octaves 60 Hz – 5 kHz is 1 (`body_fit.py`'s `normalise`, from 60 Hz here).
  - **What this table does to the low notes** [P, review; neck pickup, the position shelf and the
    radiation high-pass included; levels re the note's 2nd harmonic]: E1's fundamental **−10.5 dB**
    (3rd harmonic +5.3 dB): heard through its harmonics, as §1.2 asks. A1's fundamental −11 dB under a
    2nd harmonic that sits on T1. D2's and G2's fundamentals within 2 dB of their 2nd harmonics. **A2
    sits on T1: its fundamental is 12 dB over its 2nd harmonic**, and 8 dB over the G♯ and B♭ beside
    it. A real bass has such a note; at Q 20 it may read as a boom on every A. The ear decides between
    Q 20 and Q 12 for T1 on the walking-line render before the table is frozen.
  - **Generated**, like gfx-acoustic's: `gfx-upright/tools/upright_body.py` (numpy, fixed seeds) writes
    `src/bodies.rs` (one `gfx_dsp::body::BodyData`, `measured` false, `force_like` false, `rho` 1) and
    `data/upright.f32` (1,024 taps, 48 kHz);
  - **radiation high-pass**: 2nd order at 50 Hz, Q 0.7, on the body's output ("radiates poorly below
    100 Hz, in particular below its Helmholtz resonance") [V, voicing of the corner U]. At 41 Hz this is
    ≈ −5 dB re 100 Hz on top of the mode skirt (one SVF high-pass after the body's sum, in this crate).
    The skirt does most of the work: A0's band-pass alone is 20 dB down at 41 Hz;
  - high band (above 1 kHz): synthetic decaying noise (gfx-acoustic's parametric v1: T60 tilted from
    80 ms at 1 kHz to 25 ms at 8 kHz, seeded), 1,024 taps at 48 kHz, its 1.6 – 4 kHz level 16 dB under
    the modal peak [U, by ear: a miked upright has little up there];
  - Gut Upright uses the same body (the body is the instrument; gut vs steel is the string, §2.3, §2.6).
- **Acoustic Bass**: gfx-acoustic's **Jumbo** parametric table at size **125 %** (its A0 is 93.5 Hz in
  `bodies.rs`: 74.8 Hz at 125 %; the draft's "≈ 80 Hz" was a guess. `size` multiplies this 125 %),
  through the shared engine; gfx-upright depends on gfx-acoustic as a library for the table (gfx-bassdi
  uses gfx-comp the same way).
- **Phase 2: our measurement.** gfx-acoustic's protocol (§2.6 there) on a real upright: a bridge-wing
  piezo (force) and an omni at 50 cm in front of the bridge, 5 – 8 min of pizzicato, H1 over playing,
  the fit by gfx-bench `body-fit`. The force reference avoids any magnetic pickup on the upright. Needs
  an upright and its owner's consent (open question §10).
- `body`: gfx-acoustic's id and law (relative, (body − 50) × 0.24 dB on the modal bank, ±12 dB);
  `size` 70 – 140 % (gfx-acoustic's).

### 2.8 Slap layer (any model; meant for Gut Upright)

Rockabilly slap has two percussive parts [I]: the string pulled away and **snapping back on the
fingerboard** (a click on the note) and the **palm slapping the strings** between notes (played by the
player: on an electric it is a muted string click, present in the DI, and the attack shaper passes it).
We can synthesize only the first.

- On every **pick** event (not legato): a burst of seeded white noise (gfx-dsp `noise::White`),
  band-passed (SVF, 2.2 kHz, Q 1.2) plus a 4 ms ring at 1.1 kHz (one SVF band-pass at Q 8), envelope
  0.3 ms attack, 3 ms decay; peak level (`slap` / 100) · s₀ · 10^(−12 / 20) × the **phrase** level
  (linear, §2.2) [U, voicing]: the note's own level is not known when the pick fires. s₀ is the strength
  at the event.
- Inserted after the shaper and before the body (the click excites the body as on the instrument).
- `slap` 0 % = off, bit-exact. Deterministic (seed reset on `reset`).

### 2.9 Output, mix, stereo

- `low_cut` (gfx-delay / gfx-acoustic id): 2-pole SVF high-pass, 20 (off) – 300 Hz.
- `comp`: gfx-comp's engine as a library, colour off, Opto, one knob (gfx-acoustic §2.8, the same law:
  threshold −6 − 24c dBFS, ratio 1 + 3c, 15 / 150 ms, auto make-up). `gr` the shared meter.
- **K(model)**: fixed per model so that the defaults come out at the bypass loudness (±1 LU on golem's
  three bass DIs), measured once on the bench and hard-coded (gfx-fuzz's rule); then `level`.
- **Mix**: law **linear crossfade**, out = (1 − m) · dry′ + m · wet. dry′ is the DI through the Tree's
  **all-pass twin** (gfx-bassdi's coherence rule) while the shaper runs, so a partial mix of a body-less
  model (Fretless, Muted) has no comb at the crossovers. `crossover::Tree` has no twin of its own
  (`Twin` belongs to `Split`): the twin is **a second `Tree` at the same frequencies fed the DI, its
  bands summed** (an all-pass by construction), run only while `mix` < 100 % and the shaper is on
  (+ 30 ns, §2.10). With the body on, a
  partial mix colours like a pickup + mic blend (gfx-acoustic's statement), benched.
- **Layouts**: **1 / 1 first** (a bass lane stays mono), 2 / 2 second. In 2 / 2 the input is the mean of L
  and R, everything runs once, and the body's high-band FIR runs with two seeds; `width` (0 – 100 %)
  crossfades the second channel's kernel from the first seed to the second (gfx-acoustic's blended-
  kernel trick, one kernel per channel). The slap and the modal bank stay centred.
- **Bypass**: nih-plug's bypass parameter, 10 ms crossfade. Body tail < 1 s: no trails mode.

### 2.10 Switching, smoothing, latency, CPU

- **`model`**: during a **30 ms** crossfade the audio stages run twice (source, attack, growl, shaper
  gains, body: old voicing and new), their outputs crossfaded. The control side chain runs once and
  feeds both. Each has its own shaper state: the new one starts from a copy of the old one's r_b and
  timers (no jump), then grows at its own ρ.
- **`pickup`, `pickup_pos`**: 30 ms crossfade of two source filters.
- `growl`, `decay`, `body`, `attack`, `mix`, `top`, `growl_pitch`, `piezo`, `level`: gfx-dsp
  `exp_smooth` (the contract's EXP rule). Values that act per event (`slap`, `sens`) are read at the
  event.
- **Latency 0 reported.** Every stage is causal: IIR filters (dispersion only), the direct-form FIR with
  the onset trimmed, gains computed from the past. YIN and Flux run on the side chain; their delay is a
  control delay (the growl's pitch arrives 26 – 59 ms after a new note and the legato re-arm 40 – 58 ms
  after the change, §2.2).
- **CPU per mono sample at 48 kHz [A, from the neighbours' measured figures]**:

  | Stage | Cost |
  |---|---|
  | Control: Level, Pick, Flux (16 bands), YIN decimated to 6 kHz, transient detector | ≈ 90 – 140 ns (Flux and YIN dominate; [U]). YIN's share [A, review]: a 163 × 163 difference function every 256 host samples, 104 multiply-adds per sample, half the guitar detector's |
  | Source (3 biquads + 2 shelves) | ≈ 12 ns |
  | Attack shelves (two TPT one-poles) + growl SVF | ≈ 15 ns |
  | Tree (4 bands LR4) + 4 sliding maxima + gains every 8 samples | ≈ 35 – 45 ns (+ ≈ 30 ns for the dry's second Tree at `mix` < 100 %) |
  | Body: 14 modes (Upright) / 48 (Jumbo) + 1,024-tap FIR | ≈ 20 – 50 + 36 – 53 ns (gfx-acoustic [P there]) |
  | Comp, low_cut, level, mix | ≈ 20 ns |
  | **Upright at defaults** | **≈ 0.25 – 0.33 µs** (≈ 1.3 – 1.6 % of a core) |
  | **Fretless at defaults** (no source, no body) | **≈ 0.18 – 0.23 µs** |
  | Worst: 2 / 2, model crossfade Acoustic Bass ↔ Upright, slap on | ≈ 0.7 µs |

  "light" in golem.fm's classes. The FIR's cost grows with the square of the rate (gfx-acoustic §2.11):
  ×4 at 96 kHz, ×16 at 192 kHz for that row alone.
- **Rates 44.1 – 192 kHz**: every time constant in seconds; the SVF modes through `tan_fast` are valid to
  0.45 fs (the body engine clamps there); the FIR resampled at `initialize`
  (gfx-dsp `fir::resample_kernel_causal`, as gfx-acoustic); YIN decimated by round(fs / 6,000) (7 at
  44.1 kHz, 8 at 48, 16 at 96, 32 at 192) after two 2-pole low-passes at 1.2 kHz.
- **Denormals**: FTZ / DAZ in `process`; the bank flushed below −200 dB (gfx-acoustic).

### 2.11 Hard problems, and the gate before the rest is coded

1. **The note shaper on real playing** (the pedal stands or falls on it). On golem's three bass DIs
   (`finger`, `pick`, `sustain`) and on Raph's annotated DIs (walking line, legato line with
   hammer-ons and slides, double stops, open strings left ringing):
   - T60 per band on held notes within ±15 % of the targets (Upright, Gut, Muted), fitted on the output's
     fall from −5 to −35 dB (the 48 dB cap ends the law below that);
   - **no audible pumping or beat deepening** where gfx-acoustic's k-law (run at k = 4 for comparison)
     shows it;
   - **picks** (the row the pedal stands on): of the annotated plucked notes, **≥ 98 % re-armed within
     10 ms**, repeated notes at the same pitch and level included (eighths and sixteenths at 100 – 140
     BPM, fingers and pick); **false picks ≤ 1 per 100 notes**, none in a tail more than 30 dB under the
     phrase;
   - **legato**: fraction of annotated legato notes re-armed and the delay, for the band rule alone,
     + Flux, + YIN (with `PitchJump`'s scaled times): target **≥ 90 %** of the hammer-ons, pull-offs
     and landed slides of a second to a fifth, within **60 ms at E1, 55 ms at A1, 50 ms at E2, 45 ms at
     A2** (the detector's own delay, §2.2). Flux stays only if it re-arms notes the other two miss;
   - **the late re-arm heard**: Upright and Muted on the legato take, `legato` 50 against `legato` 0,
     blind: does the 20 ms return read as a swell or a second attack? If it does, a legato event only
     restarts the timers (r_b is kept: the note continues from where the decay was, and decays at ρ
     again after its hold) and the growl;
   - **old tail return**: reported in dB per band on the open-strings take (no threshold: §2.6).
   **Fallback** if the pick rows fail after tuning the floor and `sens`: `DEPTH_CAP_DB` 48 → **24 dB**.
   A missed pick then costs at most 24 dB and a false one returns at most 24 dB; the targets hold over
   the first 24 dB of each note's fall, which carries the heard length, and under it the DI's own slow
   tail comes back 24 dB down (audible solo on Upright and Muted, covered in a band). The draft's
   fallback (freeze the gain while the band rises) is withdrawn: frozen at −30 dB, a missed note is
   still 30 dB down, and where the band does rise the band rule has already re-opened it.
2. **Growl: pitch-relative peak vs fixed-Hz peak vs pitch-synchronous comb**, blind A / B on fretless
   lines and upright walking lines, same G_m, and each against the stage off (does a moving peak read
   as a mwah at all, or as an auto-wah?). Plus, on the annotated takes, YIN in the first 60 ms of each
   note: the delay of the first confident correct reading per string (26 – 59 ms on the three DIs at
   review), wrong confident readings, octave errors on the E string. Decides whether f0 is used (§2.5);
   the Upright's attack growl is judged on the previous note's pitch, as it will run.
3. **Does the upright read as an upright without a measured body?** The listening row against MODO
   BASS 2's Studio Upright and Rockabilly playing the same line by MIDI (if Raph has it) or against
   reference recordings (§5). If the parametric body is the weak link, the measurement (§2.7) comes
   before the pedal ships. **There is no partial ship** (review): `model` only grows at the end, the
   Upright is its first option, its default and the block's name, so the six models ship together or
   the pedal waits. A measured body later replaces the Upright's table in a minor release (a better
   voicing of the same model, as gfx-acoustic's Concert went from parametric to fitted).

Order of work: gfx-dsp `body` move (null and CPU on gfx-acoustic) and `PitchJump::set_times` (null on
gfx-swell, gfx-sustainer, gfx-polysynth), then the control side chain + shaper in gfx-bench on the DIs
(gate 1), then the growl (gate 2), then the rest.

### 2.12 What it cannot do, and other decisions

- **Slides, glissandi, fretless intonation and the player's vibrato are not invented.** A fretted bass
  slides in semitone steps; the pedal hears those steps. Smoothing them would need a pitch shifter on
  the audio path (latency, artefacts) and a guess of the intended glide. Out of scope; gfx-correct
  (Chromatic, slow) after the pedal can soften steps, with its own latency [I].
- **No physical fingerboard contact**: it needs the string's displacement field, which a DI does not
  carry. The growl is a parametric image of its spectral signature (§2.5).
- **No arco** (bowed): the stick-slip excitation and its noise cannot be derived from a pluck. A bowed
  sound from a DI belongs to gfx-swell + gfx-formant territory.
- **The electric's combs** (pluck position, pickup position, per string) stay; only their average is
  corrected (§2.3).
- **Chords**: two notes in one band share a gain; the law is designed for lines and double stops.
- **A string left ringing comes back under the next pluck** at its DI level (§2.6, old tails): one gain
  per band cannot hold one string down and let another through. Mute as on the instrument.
- **A legato note is re-armed 40 – 58 ms late, or not at all** (an octave hammer-on, a slide the pitch
  track cannot follow): it then keeps the previous note's decay, as on an upright.
- **One pedal, not two** (upright + fretless): they share every stage (control, attack, growl, shaper,
  output), the defretter market puts them together (Bass9), and a bass lane wants one block for "make
  this bass something else". The fretless models simply skip source and body.
- **Not an Upright model in gfx-acoustic** (its §2.6 planned one as phase 2): gfx-acoustic's decay law,
  bands, block category (`amp`, roles guitar) and face are guitar-shaped, and the fretless has no place
  there. This pedal takes the body engine (moved to gfx-dsp) and gfx-acoustic's planned `Upright` is
  dropped from its list (it was never added). Raph's call (§10).
- **Piccolo bass** is an octave up: gfx-octaver / gfx-pitch, not here.

### 2.13 What is reused, what is new

| Piece | From | Use here |
|---|---|---|
| `pickup` (EMF inverse, position shelf prototype) | gfx-dsp | §2.3 |
| Body engine (modal + blended FIR + piezo voice) | gfx-acoustic → **gfx-dsp `body`** (move, null) | §2.7 |
| Jumbo body table | gfx-acoustic (library dependency) | Acoustic Bass |
| `crossover::Tree` and its all-pass twin | gfx-dsp | Shaper bands, coherent dry |
| `envelope::SlidingMax`, `sidechain`, `transient`, `svf::OnePoleTpt` | gfx-dsp (gfx-transient) | Detectors, attack shaper |
| `onset::Level`, `Pick`, `Flux`, `PitchJump` (+ **`set_times`**, new, defaults unchanged); `detect` (YIN, decimated) | gfx-dsp (gfx-tuner, gfx-sustainer) | Events, legato, f0 |
| `svf` (`tan_fast`), `noise::White`, `fir` (`resample_kernel_causal`) | gfx-dsp | Growl, slap, high band, resampling |
| `Comp` engine, colour off | gfx-comp (library) | One-knob comp |
| `smooth`, `exp_smooth` | gfx-dsp | Parameters |
| **New**: the note shaper (time law, re-arm, bounds), the growl engine, the slap layer, the upright parametric body table, model voicings, K table | this crate | — |

The note shaper may later replace gfx-acoustic's decay law as an option (open question §10); it moves to
gfx-dsp only when a second crate uses it.

## 3. Parameters

New block: no catalogue ids to keep. Shared ids with their shared meaning: `model`, `mix` (law stated),
`gr`, `state`, `bypass`, `level`, `low_cut`; gfx-acoustic's `body`, `top`, `size`, `piezo`, `comp`,
`width`, `pickup` (same list), `pickup_pos` (gfx-acoustic's list, `Neck + Bridge` appended here only);
gfx-bassdi's `low_note`; gfx-swell's `sens` and `legato` (0 – 100 %, 50). `growl` exists in gfx-formant
with another meaning (a voice's roughness, default 0): the two are different blocks' ids, not a shared
one, and are never mapped to each other. Linear ranges; enums only grow at the end; no default depends on another
parameter (models own their voicing; `growl`, `decay`, `attack`, `body`, `top` are relative).

### 3.1 Front panel (the face)

| id | Name | Type | Range | Default | Unit | Smooth | EXP | Role |
|---|---|---|---|---|---|---|---|---|
| `model` | Model | enum | Upright · Gut Upright · Fretless · Fretless Flat · Acoustic Bass · Muted | Upright | — | 30 ms crossfade | | The instrument: owns attack, growl, decay, source and body voicings |
| `growl` | Growl | float | 0 – 100 | 50 | % | exp_smooth | ✓ | The string on the fingerboard: an upright's growl, a fretless's mwah. 0 = off, 50 = the model's, 100 = double |
| `decay` | Decay | float | 0 – 100 | 50 | % | exp_smooth | ✓ | How each note dies, per band: 0 = the bass's own, 50 = the model's, 100 = double (shorter upright, longer fretless upper mids) |
| `body` | Body | float | 0 – 100 | 50 | % | exp_smooth (dB) | ✓ | The wooden body's resonances, ±12 dB around the model's own (50 %). Acoustic models only |
| `attack` | Attack | float | 0 – 100 | 50 | % | exp_smooth | ✓ | Pluck shaping: thump and clank. 0 = the bass's own attack, 50 = the model's, 100 = double |
| `mix` | Mix | float | 0 – 100 | 100 | % | exp_smooth | ✓ | Linear crossfade, 0 = the bass, 100 = the transformed bass. EXP: morph mid-song |

### 3.2 Expert

| id | Name | Type | Range | Default | Unit | Smooth | EXP | Role |
|---|---|---|---|---|---|---|---|---|
| `pickup` | Pickup | enum | Single Coil · Humbucker · P-90 · Active · Piezo | Single Coil | — | 30 ms | | **setup_only**. The bass's pickup (J = Single Coil, P / MM = Humbucker); acoustic models only |
| `pickup_pos` | Pickup Position | enum | Neck · Middle · Bridge · Neck + Middle · Middle + Bridge · Neck + Bridge | Neck | — | 30 ms | | **setup_only**. Position shelf to the bridge force (§2.3); acoustic models only |
| `low_note` | Lowest Note | float | 20 – 100 | 41.2 | Hz | 100 ms | | **setup_only**. Lowest open string (golem sets it from the lane's tuning): detector windows, YIN range |
| `sens` | Sensitivity | float | 0 – 100 | 50 | % | per event | | Pick detection: higher re-arms on softer plucks |
| `legato` | Legato | float | 0 – 100 | 50 | % | per event | | Hammer-ons, pull-offs and slides start a new note (pitch + flux): how readily. 0 = off, they keep the previous note's decay. gfx-swell's id, range and law |
| `floor` | Floor | float | −90 – −40 | −70 | dBFS | 30 ms | | Below it nothing is re-armed or lengthened |
| `growl_pitch` | Growl Pitch | float | 0 – 100 | 50 | % | exp_smooth | ✓ | Formant height, ±1 octave around the model's (50 %) |
| `growl_speed` | Growl Speed | float | 0 – 100 | 50 | % | 30 ms | | How fast the formant falls: 0 = 4× slower, 50 = the model's, 100 = 4× faster |
| `top` | Top | float | 0 – 100 | 50 | % | exp_smooth (dB) | ✓ | ±10 dB shelf at 2.5 kHz on the string before the body, 50 % = the model's: brightness and pickup trim |
| `size` | Size | float | 70 – 140 | 100 | % | 30 ms | ✓ | Body scale (modes at f · 100 / size). Acoustic models only |
| `piezo` | Piezo Blend | float | 0 – 100 | 0 | % | exp_smooth | ✓ | Adds a bridge piezo to the miked body: the stage upright. Acoustic models only |
| `slap` | Slap | float | 0 – 100 | 0 | % | per event | | Fingerboard snap on each pluck (rockabilly) |
| `low_cut` | Low Cut | float | 20 – 300 | 20 | Hz | 30 ms | | 2-pole high-pass, 20 = off: band mix, stage feedback |
| `comp` | Comp | float | 0 – 100 | 0 | % | 20 ms | | One-knob Opto compressor, auto make-up |
| `width` | Width | float | 0 – 100 | 40 | % | 20 ms | | 2 / 2 only: decorrelation of the body's high band |
| `level` | Level | float | −24 – +12 | 0 | dB | exp_smooth | ✓ | 0 dB = the bypass loudness on every model |
| `bypass` | Bypass | bool | off / on | off | — | 10 ms | | `make_bypass` |

Read-only meters: `gr` (0 – 30 dB, shared id), `state` (0 silent · 1 attack · 2 decay · 3 lengthened).

- **No gestures** (nothing here is a footswitch performance bool).
- **setup_only**: `pickup`, `pickup_pos`, `low_note` (written by golem at insert; kept out of scenes and
  EXP).
- `depends` (groups.json): `pickup`, `pickup_pos`, `size`, `piezo`, `body` → `model` ∈ {Upright, Gut
  Upright, Acoustic Bass}; `width` acts in 2 / 2 only (as gfx-acoustic). `depends` takes one option
  today (`{"param", "equals"}`, checked by the builder). **v1 writes no `depends` for this pedal**
  (review): the knobs are inert on the models they do not act on and their help says so; an `in` list
  is asked of golem-rack and the builder as a follow-up, for this pedal and the next that needs it.

**Expert groups** (`visuals/data/groups.json`, no Custom switches: the models are not registers):

```json
"gfx-upright": [
  {"id": "bass", "name": "Bass", "custom": null, "params": ["pickup", "pickup_pos", "low_note"]},
  {"id": "notes", "name": "Notes", "custom": null, "params": ["sens", "legato", "floor", "slap"]},
  {"id": "growl", "name": "Growl", "custom": null, "params": ["growl_pitch", "growl_speed", "top"]},
  {"id": "body", "name": "Body", "custom": null, "params": ["size", "piezo"]},
  {"id": "output", "name": "Output", "custom": null, "params": ["low_cut", "comp", "width", "level", "bypass"]}
]
```

## 4. golem integration

- **Catalogue entry (proposal for golem-rack, its next catalogue version; v52 is current)**:

  ```json
  {"type": "bass-sim", "name": "Upright / Fretless", "category": "filter", "engine": "plugin",
   "plugin": "VST3: GoleM FX Upright (GoleM)", "short": "Upright", "color": "#16130f", "roles": ["bass"],
   "params": [
     {"id": "model", "name": "Model", "type": "enum", "options": ["Upright", "Gut Upright", "Fretless", "Fretless Flat", "Acoustic Bass", "Muted"], "default": "Upright"},
     {"id": "growl", "name": "Growl", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0, "exp": true},
     {"id": "decay", "name": "Decay", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0, "exp": true},
     {"id": "body", "name": "Body", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0, "exp": true},
     {"id": "attack", "name": "Attack", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0, "exp": true},
     {"id": "mix", "name": "Mix", "min": 0, "max": 100, "default": 100, "unit": "%", "fmt": 0, "exp": true}],
   "note": "golem-fx bass transformer: a fretted electric bass becomes an upright (steel or gut), a fretless with its mwah, an acoustic bass guitar or a foam-muted bass. Put it first on the clean DI, before comp, drive and the bass amp/DI.",
   "quarantine": "golem-fx only: no original plugin plays this block. Offered where golem-fx plays it (Golem Engine, or REAPER with the plugin installed); elsewhere out of the drawer, the AI vocabulary and the compile."}
  ```

  - **Category `filter`**: it reshapes each note's spectrum in time, the defretter's family (Boss lists
    it with the filters [I]). Not `amp` (gfx-acoustic's): an upright through a bass amp or DI is a real
    rig, so no "stacked cab" warning; and the fretless models are plainly pre-amp effects. golem-rack's
    call.
  - `roles: ["bass"]`; a guitar lane playing bass parts is the guitarist's choice (could add `guitar`
    later: the shaper's windows follow `low_note` anyway).
- **What golem-rack must do**: write `low_note` from the lane's tuning and `pickup` / `pickup_pos` from the
  instrument when known (as for gfx-acoustic / gfx-bassdi); `depends` with an option list; place it first
  on a bass lane after the tuner / gate. No key input, no routing.
- **What golem.fm's AI should know**: needs a clean DI (no drive or octaver before it: onsets and YIN);
  the fretless effect shows on held, melodic notes, not on fast lines; Muted and Upright are the "short
  note" choices; follow it with gfx-bassdi (cab Smooth, low gain) or an amp for a stage sound, with
  gfx-reverb for a room. Presets only (rule `presets-by-id`).

## 5. Factory presets (`presets/gfx-upright.json`)

`type` is `bass-sim` for all; `level_db` 0 (levelled before the tag with `tools/preset-levels.py`,
**given the bass DIs**: its default DIs are the guitar's `clean` and `funk`, so pass
`~/golem/library/di-refs/bass/finger` and `pick` converted to WAV as arguments).
References are "in the spirit of" (`verified: false`) unless sourced.

```json
[
 {"id": "upright-walking", "type": "bass-sim", "name": "Walking upright", "desc": "Steel-string upright pizzicato: thump, short woody notes, weak low fundamentals, light growl", "inst": "bass", "genres": ["jazz"], "subgenres": ["straight-ahead-jazz", "hard-bop"], "gain": "clean", "use": "rhythm", "refs": [{"artist": "Ray Brown", "why": "round, swinging steel-string pizzicato walking lines", "verified": false}], "level_db": 0, "tags": ["warm", "vintage"], "default": true, "params": {"model": "Upright", "growl": 50, "decay": 50, "body": 50, "attack": 50, "mix": 100}, "notes": "The model at its own voicing; neck pickup, fingers"},
 {"id": "upright-ballad", "type": "bass-sim", "name": "Ballad upright", "desc": "Upright with longer notes and more body, soft attack, gently compressed for slow tempos", "inst": "bass", "genres": ["jazz"], "subgenres": ["cool-jazz", "vocal-jazz"], "gain": "clean", "use": "rhythm", "refs": [], "level_db": 0, "tags": ["warm", "subtle"], "default": false, "params": {"model": "Upright", "growl": 30, "decay": 35, "body": 62, "attack": 40, "comp": 20}},
 {"id": "upright-hard-growl", "type": "bass-sim", "name": "Hard-plucked growl", "desc": "Upright with a strong fingerboard growl on hard plucks and a forward attack", "inst": "bass", "genres": ["jazz"], "subgenres": ["post-bop", "hard-bop"], "gain": "clean", "use": "solo", "refs": [{"artist": "Charles Mingus", "why": "hard, growling pizzicato attack", "verified": false}], "level_db": 0, "tags": ["aggressive", "vintage"], "default": false, "params": {"model": "Upright", "growl": 85, "decay": 50, "body": 50, "attack": 70, "growl_pitch": 45}},
 {"id": "upright-stage-piezo", "type": "bass-sim", "name": "Stage upright (mic + piezo)", "desc": "Upright with a bridge piezo blended in, lows trimmed and light comp for a loud stage", "inst": "bass", "genres": ["folk", "jazz"], "subgenres": ["contemporary-folk", "indie-folk"], "gain": "clean", "use": "rhythm", "refs": [], "level_db": 0, "tags": ["modern"], "default": false, "params": {"model": "Upright", "piezo": 50, "low_cut": 45, "comp": 30, "body": 45}},
 {"id": "rockabilly-slap", "type": "bass-sim", "name": "Rockabilly slap", "desc": "Gut-string upright with a fingerboard snap on every pluck, very short notes, big thump", "inst": "bass", "genres": ["rock", "punk"], "subgenres": ["rockabilly", "psychobilly"], "gain": "clean", "use": "rhythm", "refs": [{"artist": "Stray Cats", "song": "Rock This Town", "why": "slapped upright driving a rockabilly trio", "verified": false}], "level_db": 0, "tags": ["vintage", "tight"], "default": false, "params": {"model": "Gut Upright", "slap": 70, "attack": 65, "decay": 55, "growl": 40}},
 {"id": "bluegrass-thump", "type": "bass-sim", "name": "Bluegrass thump", "desc": "Gut-string upright, round thump on the beat, short notes, a little snap", "inst": "bass", "genres": ["folk"], "subgenres": ["bluegrass", "americana"], "gain": "clean", "use": "rhythm", "refs": [], "level_db": 0, "tags": ["warm", "vintage"], "default": false, "params": {"model": "Gut Upright", "slap": 15, "growl": 30, "body": 60, "attack": 55}},
 {"id": "fretless-mwah", "type": "bass-sim", "name": "Fretless mwah", "desc": "Fretless roundwound: no fret clank, soft attack then a down-sweeping mwah, singing upper mids", "inst": "bass", "genres": ["jazz"], "subgenres": ["jazz-fusion", "jazz-funk"], "gain": "clean", "use": "lead", "refs": [{"artist": "Jaco Pastorius", "song": "Continuum", "why": "fretless roundwound mwah on held melodic notes", "verified": false}], "level_db": 0, "tags": ["bright"], "default": false, "params": {"model": "Fretless", "growl": 55, "decay": 50, "attack": 50}, "notes": "Bridge pickup works best; the mwah shows on held notes"},
 {"id": "fretless-singing-lead", "type": "bass-sim", "name": "Singing fretless lead", "desc": "Fretless with strong mwah and longer upper-mid sustain, compressed for melodies", "inst": "bass", "genres": ["pop", "rnb"], "subgenres": ["sophisti-pop", "blue-eyed-soul"], "gain": "clean", "use": "lead", "refs": [{"artist": "Paul Young", "song": "Wherever I Lay My Hat (That's My Home)", "why": "Pino Palladino's melodic fretless line singing over a pop ballad", "verified": false}], "level_db": 0, "tags": ["modern"], "default": false, "params": {"model": "Fretless", "growl": 75, "decay": 75, "comp": 35, "growl_speed": 40}},
 {"id": "fretless-flat-dark", "type": "bass-sim", "name": "Dark fretless flats", "desc": "Fretless flatwound: dark, round, a soft cello-like swell instead of a bright mwah", "inst": "bass", "genres": ["rock", "pop"], "subgenres": ["roots-rock", "art-pop"], "gain": "clean", "use": "lead", "refs": [{"artist": "The Band", "why": "Rick Danko's round, dark fretless tone of the early 70s", "verified": false}], "level_db": 0, "tags": ["dark", "warm"], "default": false, "params": {"model": "Fretless Flat", "growl": 50, "decay": 55}},
 {"id": "fretless-touch", "type": "bass-sim", "name": "Fretless touch", "desc": "A light fretless colour blended with the bass: clank gone, a hint of mwah", "inst": "bass", "genres": ["pop", "rnb"], "subgenres": ["adult-contemporary", "neo-soul"], "gain": "clean", "use": "rhythm", "refs": [], "level_db": 0, "tags": ["subtle"], "default": false, "params": {"model": "Fretless", "growl": 25, "decay": 30, "mix": 70}},
 {"id": "acoustic-bass-unplugged", "type": "bass-sim", "name": "Unplugged acoustic bass", "desc": "Acoustic bass guitar: jumbo flat-top body, medium-short notes, woody mids", "inst": "bass", "genres": ["rock", "folk"], "subgenres": ["alternative-rock", "contemporary-folk"], "gain": "clean", "use": "rhythm", "refs": [{"artist": "Nirvana", "why": "Krist Novoselic's acoustic bass guitar on the MTV Unplugged set", "verified": false}], "level_db": 0, "tags": ["warm"], "default": false, "params": {"model": "Acoustic Bass", "body": 55}},
 {"id": "muted-motown-thud", "type": "bass-sim", "name": "Foam-mute thud", "desc": "Foam-muted bass: very short round notes, thump kept, top end gone", "inst": "bass", "genres": ["rnb"], "subgenres": ["motown", "classic-soul"], "gain": "clean", "use": "rhythm", "refs": [{"artist": "James Jamerson", "why": "muted flatwound thud under 60s soul", "verified": false}], "level_db": 0, "tags": ["vintage", "dark"], "default": false, "params": {"model": "Muted", "attack": 55}},
 {"id": "muted-pick-session", "type": "bass-sim", "name": "Picked and muted", "desc": "Muted bass played with a pick: short notes, a clear click on the attack", "inst": "bass", "genres": ["rock", "pop"], "subgenres": ["sunshine-pop", "pop-rock"], "gain": "clean", "use": "rhythm", "refs": [{"artist": "Carol Kaye", "why": "pick and felt mute on 60s session bass", "verified": false}], "level_db": 0, "tags": ["vintage", "tight"], "default": false, "params": {"model": "Muted", "attack": 25, "decay": 45}},
 {"id": "dub-round-thud", "type": "bass-sim", "name": "Dub round thud", "desc": "Muted model with the attack softened: deep, round, short notes for reggae and dub", "inst": "bass", "genres": ["caribbean"], "subgenres": ["roots-reggae", "dub"], "gain": "clean", "use": "rhythm", "refs": [], "level_db": 0, "tags": ["dark", "warm"], "default": false, "params": {"model": "Muted", "attack": 20, "decay": 35, "comp": 25}}
]
```

(14 presets; one default for (`bass-sim`, `bass`). Every `desc` ≤ 120 characters, names ≤ 40; every
genre and sub-genre id checked against `presets/genres.json` at review. References changed at review:
the artist of "Wherever I Lay My Hat" is Paul Young (the bassist goes in `why`); Japan's "Ghosts" is a
sparse synthesizer arrangement and Mick Karn's tone was not a dark flatwound one, so the dark preset
points to Rick Danko (unverified, like the others);
"MTV Unplugged in New York" is an album, not a song.)

## 6. golem.fm AI guide entry (`visuals/data/ai.json`)

```json
"gfx-upright": {
  "purpose": "Turns a fretted electric bass DI into an upright (steel or gut slap), a fretless with its mwah, an acoustic bass guitar or a foam-muted bass.",
  "roles": ["bass"],
  "position": "input",
  "position_note": "First on the clean bass DI, before comp, drive, octaver and the bass amp/DI; reverb after.",
  "pairs_well_with": [
    {"id": "gfx-bassdi", "why": "A clean bass DI stage after it (low drive, cab Smooth) gives the stage upright or fretless rig"},
    {"id": "gfx-reverb", "why": "A small room after the upright models places the instrument; the pedal has no room of its own"},
    {"id": "gfx-comp", "why": "Evens a fretless melody after it; the Upright models want little compression"}
  ],
  "avoid": [
    {"id": "gfx-drive", "why": "Drive before it hides the plucks and pitch it reads; put any drive after it"},
    {"id": "gfx-acoustic", "why": "A second body model; it is a guitar pedal"},
    {"id": "gfx-octaver", "why": "An octave before it confuses the pitch and onset detection"}
  ],
  "cpu": "light",
  "cpu_note": "Estimate: 0.25-0.33 µs mono (Upright), 0.18-0.23 µs (Fretless); worst ~0.7 µs in 2/2 during a model crossfade",
  "setup_only": ["pickup", "pickup_pos", "low_note"]
}
```

## 7. Visuals

- **Finish**: anodized (`CRATE_FINISH['gfx-upright'] = 'anodized'`; the `filter` family is anodized
  anyway).
- **Hue: ebony `#16130f`** (`METAL_CRATE_HUE['gfx-upright']`): the fingerboard of an upright and of a lined
  fretless, black anodized. ΔE\*ab [A, the suite's CIELAB script on every hue in `golem-pedals.js`]:
  **33** from gfx-acoustic's rosewood (the suite's accepted minimum), 35 dynamics slate, 39 gfx-radio,
  44 gapmeter grey. Every wood brown tried was 6 – 22 from rosewood or copper (`#7a3a12` 18, `#4a2a0a`
  11, `#a8541a` 6): the wood space is taken (review: a scan of 3,888 colours finds none between 10° and
  55° of hue at ΔE ≥ 31 from the 29 hues of `golem-pedals.js` and the new pedals'; the figures above
  reproduce). **Risk**: the blackwork family (gfx-met, gfx-emet, gfx-shem, gfx-golem) is black lacquer
  with off-white ink (`BW_INK` `#ecebe6`), and it is in no hue table, so the scan cannot see it: this body
  is ΔE 6.6 from black and the ivory rune ΔE 21 from that ink. What tells them apart is drawn, not
  coloured: satin anodized metal against gloss lacquer, the f-holes, no skull, a warm rune. Raph sees it
  on the family sheet beside gfx-met before it is frozen (§10); the catalogue `color` (L* 6) must also
  be checked on golem's tile, where a near-black may not read.
- **Rune colour**: `RUNE_LIGHT['gfx-upright'] = '#ead9b0'`, gut-string ivory, contrast **13.3 : 1** on the
  body [A].
- **Motif `fholes`** (new case in `motifParts`, drawn with `line()`: engraved on anodized, yellow lined in
  black on thrash): *the upright's two f-holes, flanking the rune* (no other pedal draws an instrument
  sound hole except gfx-acoustic's round rosette, which is centred on the rune).
  - Two f-holes, mirror images, at x_f = clamp(cx ∓ (cw / 2 + 13), 11, W − 11), each spanning from
    cy − 26 to cy + 26 (clipped by the face). (Review: cw runs from 48 to 68 on the 112-wide body, so the
    draft's cx ± (cw / 2 + 14) put the outer eye off the face at the widest cartouche.)
  - Each: an S-shaped stroke (two cubic Béziers: from the top eye down-and-outward to the waist, then
    down-and-inward to the bottom eye; horizontal swing ±5 px), an **upper eye** (circle r 2.6 at the
    top end, on the inner side) and a **lower eye** (circle r 3.2 at the bottom end, on the outer side:
    the lower eye of an f-hole is the larger), and the two small **nicks** at the waist (a 5 px
    horizontal tick across the S at its midpoint), opacity 1 for the S and eyes, .7 for the nicks.
  - Beside each f-hole, a fine vertical line at x = cx ± (cw / 2 + 4) from the top of the face to the
    bottom, opacity .35: a string passing the cartouche. Drawn only where it clears the f-hole's swing
    by 3 px (|x − x_f| ≥ 8); at the widest cartouche it is left out.
  - Distinct from `rosette` (concentric rings), `crescent` (wah), `swells`, `waves`, `formants`.
- **Face** (`visuals/data/faces.json`):
  `"gfx-upright": {"name": "Upright", "blocks": ["bass-sim"], "knobs": ["growl", "decay", "body", "attack", "mix"], "selectors": ["model"], "category": "filter", "color": "#16130f"}`.
  Five knobs and the model selector (Body is greyed on the body-less models through `depends`).
- **Glyph** `bass-sim` (`visuals/data/glyphs.json`, 24 × 24, stroked in currentColor; label
  "Upright / fretless bass (gfx)", `uni` "𝄢"): **an f-hole beside a plucked string**.

  ```
  <circle cx='9.5' cy='4.6' r='1.5'/>
  <circle cx='6.5' cy='19.2' r='1.9'/>
  <path d='M9.5 6.1C11.5 9.5 4.5 13.5 6.5 17.3'/>
  <path d='M6.4 11.8h3'/>
  <path d='M16 2V22'/>
  <path d='M19.5 6c-1.4 2 1.4 4 0 6s1.4 4 0 6' opacity='.45'/>
  ```

  Distinct from `acoustic-sim` (a round body with a hole), golem's `bass-di`, and the `octaver`.
- No maker's livery, logo or trademark name on the pedal.

## 8. Applications

Clean DI, first in the bass lane (after the tuner / gate), before any drive. Neck pickup for the upright
models (closest to the plucking point of an upright, §2.3), bridge pickup for the fretless (§1.3). Play
like the instrument: fingers near the end of the neck for the upright; held, melodic notes for the
fretless.

| Use | Starting settings | Feature that matters |
|---|---|---|
| Jazz walking line | Upright, all 50 %, neck pickup | Time-based decay (short notes that keep the player's dynamics), weak low fundamentals from the body's radiation |
| Jazz ballad | Upright, `decay` 35, `body` 62, `attack` 40, `comp` 20 | Longer notes without losing the body roll-off |
| Hard-plucked solo / bebop | Upright, `growl` 85, `attack` 70 | Growl scaled by pluck strength: dig in, it growls |
| Rockabilly / psychobilly | Gut Upright, `slap` 70, `attack` 65 | Fingerboard snap on each pluck; gut's very short highs |
| Bluegrass, folk | Gut Upright, `slap` 15, `body` 60 | Thump on the beat, short round notes |
| Stage upright sound | Upright, `piezo` 50, `low_cut` 45 Hz, `comp` 30 | The mic + piezo blend of a real amplified upright, feedback-safe lows |
| Fusion fretless melody | Fretless, `growl` 55, bridge pickup | Pitch-relative mwah that blooms after a soft attack, singing upper mids |
| Pop ballad fretless lead | Fretless, `growl` 75, `decay` 75, `comp` 35 | Upper-mid lengthening (bounded +9 dB, never above the floor) |
| Dark fretless (new wave, art-pop) | Fretless Flat, `growl` 50 | Darker formant, slow swell, flatwound tilt |
| Subtle fretless colour | Fretless, `growl` 25, `mix` 70 | Phase-coherent partial mix (the dry through the Tree's twin) |
| Unplugged set | Acoustic Bass, `body` 55 | Jumbo body (gfx-acoustic's table) at 125 % |
| 60s soul / Motown thud | Muted, `attack` 55 | Very short notes with the thump kept |
| Picked session bass | Muted, `attack` 25 | Short notes, the pick's click kept |
| Reggae / dub | Muted, `attack` 20, `decay` 35, `comp` 25 | Round, deep, short |
| Morph electric → upright in a song | any model, EXP on `mix` | Coherent crossfade, zero latency |
| Breathing growl on a held note | Fretless, EXP on `growl_pitch` | The formant moved by the foot, like a slow wah locked to the note |

## 9. Bench suite (on top of gfx-bench's common checks)

Synthetic plucked strings (partials with per-band T60 equal to §1.5's DI figures, inharmonicity
B 1 – 3 × 10⁻⁴, noise at −100 dBFS from the first sample, gfx-organ's rule) plus golem's bass DIs
`finger`, `pick`, `sustain`, and Raph's annotated takes when recorded. Every check at 44.1 / 48 / 96 /
192 kHz.

| Check | Pass |
|---|---|
| Latency | 0 reported; `bypass` bit-exact; `decay` 0 + `growl` 0 + `attack` 0 + body-less model + `slap` 0: output = K(model) × DI within −120 dB (identity path; K is the model's level constant, not 0 dB) |
| **Decay targets** | Held synthetic notes E1, A1, D2, G2, C3: output T60 per band (fitted from −5 to −35 dB) within ±15 % of §2.6 for every model at `decay` 50; ±20 % at 25 / 100 % for ρ × 0.5 / × 2 |
| Hold | First `hold` ms of every note: band gains 0.0 ± 0.1 dB |
| **Beats not deepened** | Two partials 2 Hz apart, 1 dB beat: beat depth in = out ±0.5 dB (gfx-acoustic's k-law at k 4 for reference: reported) |
| Player's mute | A note muted at 300 ms (−80 dB/s on the DI): output falls at ≥ the DI's rate; never rises after the mute |
| **Re-arm on picks** | Note re-picked at equal level 0.6 s later: every band back to 0 dB within detection + 3 ms; pick detection ≤ 10 ms after the onset on `finger` / `pick` (annotated) |
| **Legato** | Synthetic steps of ±2 and +5 semitones with no amplitude rise, from E1, A1, E2, A2 (targets inside the YIN range), noise at −100 dBFS: re-armed in ≥ 95 % of 40 trials each, by YIN (Flux does not see them, §2.2); delay ≤ 60 ms from E1, 55 ms from A1, 50 ms from E2, 45 ms from A2; none on vibrato ±30 ¢ at 5 Hz or a 50 ¢ bend; `legato` 0: none. The same steps 6 dB louder: re-armed by the band rule or Flux within 15 ms |
| `PitchJump::set_times` | Defaults: gfx-swell, gfx-sustainer, gfx-polysynth renders byte-identical |
| Repeated notes | The same synthetic note plucked again at the same level every 125, 250 and 500 ms (a 5 ms damped gap before each pluck), E1 and A2, every shortening model: each pluck re-arms every band within 10 ms |
| False picks | The DIs' tails and a −36 dB (re the phrase) click train: no re-arm |
| Old tail return | A ringing open E1 20 dB under a new A2, Upright and Muted: the E1's level per band at 50 ms after the pluck, re its level just before: **reported** (it returns to its DI level: §2.6, a stated limit) |
| Lengthening bound | Fretless on hiss alone at −60 dBFS: no gain above 0 dB; on a decaying note, ≤ +9 dB and none below floor + 12 dB |
| **Growl tracking** | Fretless, held E1, A1, E2, A2, D3: centre at 100 / 300 ms within ±10 % of h(t) · f0; with no confident reading since `reset` (noise in), within ±10 % of h(t) · 110 Hz; a note after a fifth's leap: the centre glides from the old pitch's to the new one's within 80 ms of the pluck, no step; never outside 200 Hz – 6 kHz |
| Growl level-independence | The same pluck at phrase levels −30 and −10 dBFS: peak gain equal within 0.5 dB; plucks 12 dB apart within one phrase: gain ratio per s |
| Growl motion | Coefficient updates every 16 samples: control-rate sidebands ≤ −80 dB (contract EXP row on `growl_pitch`) |
| Attack shaper | Fretless: 2 – 5 kHz energy in the first 20 ms of a pick −9 ± 1 dB re the DI; 0 % = untouched; level-independent above floor (gfx-transient's rows) |
| Source | Position shelf vs the analog prototype within 0.1 dB to 2 kHz per `pickup_pos`; gfx-acoustic's `pickup` invariant unchanged |
| **Body move null** | gfx-acoustic on gfx-dsp `body`: renders byte-identical, bench 28 / 28 unchanged, CPU within 3 % |
| Body | Upright modal table response within 0.5 dB of its specification; radiation high-pass −3 dB at 50 Hz ± 2 Hz; neck pickup, held synthetic notes: E1's fundamental 8 – 13 dB under its 2nd harmonic, A2's fundamental reported re G♯2's and B♭2's |
| Slap | `slap` 0 bit-exact; on picks only (never on legato); deterministic (strict null between renders) |
| Mix coherence | Fretless, `mix` 50 %, all gains 0 dB: magnitude flat within 0.1 dB (the twin) |
| Level | Each model's defaults within ±1 LU of bypass on `finger`, `pick`, `sustain` (K table); presets via `tools/preset-levels.py` |
| Model switch | Under a ringing note: no click, 30 ms crossfade; `pickup` switches 30 ms |
| Rates | T60, centres, windows within 2 % across 44.1 – 192 kHz |
| Determinism | Strict null between two renders; 2 / 2 at `width` 0: L = R |
| CPU | ≤ 0.5 µs mono at defaults (any model), ≤ 1.2 µs worst (2 / 2, crossfade, slap) at 48 kHz; reported at 96 / 192 kHz |
| **Listening** | `gfx-bench apps gfx-upright`: one render per Applications row on the three DIs; blind A / B growl peak vs fixed-Hz vs comb (§2.11); against MODO BASS 2 Studio Upright / Rockabilly / Fretless playing the same line from MIDI (if available) or reference recordings; Raph's ear decides the T60 targets, then they are frozen |

## 10. Open questions

For the reviewer (each answered in "Review (Fable 5.2, 2026-12-25)" below: 1 the time law stands, the
hybrid is withdrawn, the depth cap is the fallback; 2 h · f0 stands for the gate, f0 held, the comb
stays prototype-only; 3 none found, a voicing; 4 acceptable for a first ship as a voicing, table made
explicit; 5 inert knobs in v1; 6 YIN is half the guitar detector, Flux on trial):
1. **The time law** (§2.6) vs gfx-acoustic's level law: is the legato re-arm (Flux + YIN) good enough on
   real bass playing, or is the hybrid fallback (gain frozen while the band rises) the safer default?
2. **Pitch-relative growl** (§2.5): is h · f0 the right parametrisation of a fingerboard-contact formant,
   or should the reviewer's prototype try a fixed contact length (formant ∝ f0 · L / ℓ with ℓ fixed in
   mm, which is the same law) vs fixed Hz? And is the comb alternative worth benching?
3. **Decay targets**: no published pizzicato T60 for gut vs steel was found; is there one (Askenfelt
   1982? the UniBw report)? Until then the table of §2.6 is a voicing.
4. **Upright body v1 parametric** with only A0 and T1 sourced: acceptable for a first ship, or must the
   measurement (§2.7) come first?
5. `depends` with an option list (`model` ∈ {…}) for `body`, `size`, `piezo`, `pickup*`, and the
   growl knob on Acoustic Bass / Muted (G_m 0): extend the builder, or accept an inert knob?
6. CPU of Flux + YIN on the side chain: [U], to be measured early.

For Raph:
7. **Name**: "Upright" (proposed), "Woodbass", "Defret", "Upright / Fretless"? Block id `upright-bass` (decided: `bass-sim`).
8. **One pedal for upright + fretless** (§2.12), and **drop gfx-acoustic's planned `Upright` model** in
   favour of this pedal?
9. **Category `filter`** (proposed) or `amp` like gfx-acoustic? golem-rack's call too.
10. **Hue ebony** `#16130f`, at the suite's ΔE 33 minimum from rosewood, near the blackwork family's
    black: see it on the family sheet; alternative: none in the wood range passes (§7).
11. **Measurement**: access to an upright (bridge-wing piezo + one omni, 5 – 8 min of pizzicato) for the
    phase-2 body, and annotated bass DIs (walking, legato, double stops, open strings ringing) for the
    gate of §2.11.
12. **Bass pickup values** for `pickup` (the list is guitar pickups today) — add bass options at the end
    (`J`, `P`, `MM`) or keep the mapping of §2.3?
13. Do you have MODO BASS 2 (or another upright / fretless reference) for the listening row?

## Sources

- Boss / Roland: [GX-10 Bass Defretter](https://static.roland.com/manuals/gx-10_parameter/en-US/95915403161290635.html), [GS-10 manual page](https://www.manualsdir.com/manuals/58472/boss-audio-systems-gs-10.html?page=40), [VF-1 manual](https://www.manualslib.com/manual/315068/Boss-Vf-1.html?page=95); Zoom: [607 Bass](https://www.manualslib.com/manual/500476/Zoom-607-Bass.html?page=17), [B3](https://www.manualslib.com/manual/500465/Zoom-B3.html?page=45); [EHX Bass9 (retailer)](https://zzounds.com/item--EHXBASS9); [EBS Stanley Clarke review](https://musicradar.com/reviews/ebs-stanley-clarke-acoustic-preamp)
- IK MODO BASS 2: [MusicRadar](https://musicradar.com/news/modo-bass-2-electric-upright-bass-plugin), [Sound On Sound](https://www.soundonsound.com/reviews/ik-multimedia-modo-bass-2)
- Contact physics: Chatziioannou & van Walstijn, J. Sound Vib. 339 (2015) ([arXiv:1501.01493](https://arxiv.org/abs/1501.01493), §4 read); Bilbao & Torin, JAES 2015 ([AES](https://www.aes.org/e-lib/browse.cfm?elib=17639)); Issanchou et al., ISMA 2017 ([pdf](https://perso.ensta-paris.fr/~touze/PDF/ISMA_2017_paper_15.pdf)); Siddiq, Archives of Acoustics 2012 ([pdf](https://journals.pan.pl//Content/101574/PDF/10_paper.pdf))
- Double bass: Askenfelt in Rossing (ed.) 2010 ([Springer](https://link.springer.com/chapter/10.1007/978-1-4419-7110-4_15)); Guettler, Buen, Askenfelt, IOA ([pdf](https://www.ioa.org.uk/system/files/proceedings/k_guettler_a_buen_a_askenfelt_an_in-depth_analysis_of_the_double_bass-stage_floor_contact.pdf)); Brown 2004 ([pdf](https://doublebassblog.org/downloads/2004_Brown_WEB_Dissertation.pdf)); Wollman et al., ISMA 2010 ([pdf](https://www.phys.unsw.edu.au/jw/reprints/WollmanISMA2010.pdf))
- Forum: [TalkBass, upright sound](https://www.talkbass.com/threads/best-model-for-upright-bass-sound.980027/)
- golem-fx: gfx-acoustic (body, source, decay, its review), gfx-transient, gfx-sustainer, gfx-tuner (`detect`), gfx-bassdi (`crossover`, coherence rule, `low_note`), gfx-morph (`modal`), gfx-comp; `docs/golem-contract.md`, `docs/design-review.md`, `presets/README.md`, `visuals/README.md`

## Review (Fable 5.2, 2026-12-25)

**Verdict: build it; the time law is the right idea and nothing on the market does this job from a mono
DI. At risk on one point, the pick detector, and honest about a second, the upright's body.** The
draft's two safety nets did not hold what they promised (the hybrid law, the partial re-arm), and two of
the reused detectors do not do on a bass what the draft counted on (Flux, `PitchJump`). All four are
corrected in the body; none changes the architecture.

| | |
|---|---|
| Verdict | Strong for Muted, Fretless and Fretless Flat (shaper, attack and formant only). Good, unproven, for the Upright models: a parametric body with two unverified resonances, judged by ear at gate 3 |
| Rivals | The defretter family (Boss, Zoom): beaten on paper, since they are an envelope filter and this adds per-band decay, attack and a pitch-relative formant. No pedal or plugin turns a bass DI into an upright: no rival. MODO BASS 2 and the hex-pickup modellers are instruments, not processors: the reference to listen against, not to match (no slides, no arco, no per-string signal) |
| Main risk | A **missed pick** is a note 20 – 48 dB down, a **false pick** brings a removed tail back: the pedal stands on `onset::Pick` re-arming ≥ 98 % of plucked notes on a bass, repeated notes included. Unmeasured until Raph's annotated takes exist. Bounded fallback: the depth cap at 24 dB |

Read for the facts: `gfx-dsp/src/{onset,detect,crossover,envelope,transient,pickup,modal,fir}.rs`,
`gfx-acoustic/src/{body,bodies,decay,lib}.rs` and `tools/body_fit.py`, `visuals/js/golem-pedals.js`,
`visuals/data/{ai,groups,faces,glyphs,descriptors}.json`, `presets/genres.json`,
`tools/preset-levels.py`, the six other designs of the day. Numpy ports of `Flux`, `PitchDetector` and
`PitchJump::feed` were run under the 3 GB cap on synthetic strings (noise at −100 dBFS) and on golem's
three bass DIs (scratch scripts, not kept in the repository; the draft's `decay.py` was not kept either,
so §1.5's table was not re-run). Tag **[P]** in the body = measured at this review where it says so.

### Measured [P]

| Question | Result |
|---|---|
| Does `Flux` see a legato note? | Not a change of pitch: 0 of 96 steps of ±2 semitones with no level rise, 0 of 48 fourths, 1 of 8 fifths, 7 of 8 octaves. It sees energy: 15 of 16 of the same steps 6 dB louder; 8 of 8 first onsets |
| Does `PitchJump::feed` work on a bass YIN? | As coded (guitar times): 1 of 12 from E1 (+2 st), 5 of 12 from A1, 10 of 12 from E2, 12 of 12 from A2. With `CHANGE_MAX_MS` and `SILENT_MS` lengthened by 1.5 windows: 12 of 12 for every step whose target is in range |
| How late? | Median 53 ms from E1, 47 ms from A1, 41 ms from E2, 40 ms from A2 (max 58, 56, 48, 46 ms). The window is fixed by the range's lowest note, so a higher note does not answer much sooner |
| YIN at the start of real notes (three DIs, crude segmentation, no annotations) | First confident correct reading of a new pitch 26 – 59 ms after the pluck; 0 – 18 ms on a repeated pitch. About half the notes give 1 – 10 voiced readings over 50 ¢ off in their first 60 ms. No octave or twelfth error seen. Too few notes (about 30) to call the E string safe |
| Pluck position 0.14 → 0.25 | +0.6, −1.6, −6.6 dB on partials 1 – 3, −3.85 dB envelope. The draft's "+1.2 dB below the 2nd harmonic" was wrong; the shelf is −4.5 dB, not −5.1 |
| Position shelf table, ρ table, the +9 dB cap at 1.9 s, the radiation high-pass at 41 Hz | Reproduce (0.1 dB, 1 dB/s, 0.1 s, 0.3 dB) |
| k the level law would need | 5 – 23 (Upright), 11 – 49 (Gut), 22 – 74 (Muted); the draft said 4 – 11 |
| The upright table, once it has gains | E1's fundamental −10.5 dB re its 2nd harmonic, A2's +12 dB (on T1), 8 dB over its neighbours |
| Jumbo at 125 % | A0 74.8 Hz (the table's 93.5 Hz), not "≈ 80 Hz" |
| Hue `#16130f` | The draft's ΔE figures reproduce (33.2 rosewood, 35.5 slate, 39.5, 43.7). ΔE 6.6 from black; rune ΔE 21 from the blackwork ink. No wood hue passes: best 30.6 over 3,888 colours |
| f-hole placement | cw is 48 – 68: the draft's x put the outer eye outside the 112-wide face at the widest |
| Presets | 14 parse; every genre and sub-genre id exists; lengths within limits; one default |
| A0 60 Hz, T1 110 Hz | Not verifiable today: both links answer 404; a second search returns the "below 100 Hz" sentence and the violin's T1 only |

### Errors corrected, and why

| # | What | Why |
|---|---|---|
| 1 | **The hybrid fallback is withdrawn** (§2.11) | It froze the gain while a band rises. A missed note's gain is then frozen at −30 dB: still missed. Where the band rises, the band rule already re-opens it. It fixed nothing it was the fallback for |
| 2 | **The partial re-arm is not built** (§2.6) | min(r_b, Δ_b + 6 dB) cannot tell a ringing open string from the same note plucked again at the same level, whose low bands rise 0 – 3 dB on a DI that sustains 12 – 21 s. It would have left every repeated note 15 – 40 dB down in the lows. The bench row behind it was vacuous too: a tail 20 dB under the new note on the DI is 20 dB under it at the output with no rule at all |
| 3 | **Flux's role restated; on trial** (§2.2) | "A new note's partials appear in new bands" is what its neighbour maximum is built to ignore |
| 4 | **`PitchJump`: 70 ¢, not 60; `set_times`** (§2.2) | The constant in the code; and the guitar times lose most jumps under E2 |
| 5 | **Legato delay 40 – 58 ms**; bench and gate targets moved from 25 – 40 ms to 45 – 60 ms | The draft's targets were under the detector's own delay |
| 6 | **f0 held and glided, no confidence blend** (§2.2, §2.5) | A linear blend between h · f0 and h · 110 Hz wanders as confidence flickers; and at a new note YIN still reads the old one for 26 – 59 ms |
| 7 | Pluck shelf +0.6 / −3.9 dB (§1.2, §2.3) | Arithmetic |
| 8 | k figures (§1.4, §2.6) | Arithmetic; the corrected figures make the case for the time law stronger |
| 9 | **Acoustic Bass's reference** (§2.3) | The Jumbo table is fitted to the sound-hole EMF, not to the bridge force the draft fed it |
| 10 | Jumbo's A0 at 125 % (§2.7) | 74.8 Hz from the table |
| 11 | `legato` a float 0 – 100 %, default 50 (§3) | gfx-swell ships `legato` as that; a bool under the same id breaks the shared meaning |
| 12 | `modal::edge_fade`, gfx-dsp `ir`, "the Tree's twin" (§2.7, §2.9, §2.10) | The body engine clamps at 0.45 fs; its kernels go through `fir::resample_kernel_causal`; `Tree` has no twin: a second `Tree` summed |
| 13 | Identity bench row: K(model) × DI (§9) | K is not 0 dB |
| 14 | Combined pickup positions: mean x, as the code (§2.3) | gfx-acoustic's `POSITION_X` holds mean distances, not mean corners |
| 15 | Three preset references (§5) | Wrong artist field, wrong song, an album as a song |
| 16 | f-hole x clamped (§7) | Off the face at the widest cartouche |
| 17 | "Fretless and Muted can ship alone" removed (§2.11) | `model` only grows at the end and Upright is option 0, the default and the block's name |
| 18 | A0 / T1 tags lowered to unverified (§1.2, §2.7) | Summaries only, links dead |

### Gaps filled

- The law written as the state it is coded in (r_b, hold timer, three re-arms with their ramps), the
  band rule made proportional with a 2 dB dead zone (the draft's 6 dB switch made 5.9 dB nothing and
  6.1 dB everything).
- The level fed to `Pick::detect`, its `PickSettings` and its floor; when the strength s is read.
- The upright body as a table with gains, Qs and signs, its normalisation, its generator, the high
  band's level; what it does to E1 and to A2.
- What moving `body` to gfx-dsp is in the code, its API, the CPU condition, why it is not `modal`.
- The piezo voice (it is not in the engine), the slap's level reference, the dry's second Tree, the
  model crossfade's state, the YIN decimator per rate.
- Bench rows: repeated notes, false picks, `set_times` null, the body's E1 and A2, the late re-arm.
- The hex-pickup modellers in the survey; two limits in §2.12.

### Decisions that override the first draft

1. **Picks re-arm fully; legato re-arms late and slowly (20 ms) or not at all; nothing re-arms
   partially on an event.** A legato note that keeps the previous decay is what an upright does, and is
   accepted as the behaviour at `legato` 0 and on a miss.
2. **The fallback is the depth cap** (48 → 24 dB), one constant, decided on the pick rows of gate 1.
3. **The six models ship together.** Gate 3 decides whether the pedal waits for a measured body.
4. **No `depends` in v1** for the model-conditional knobs (inert, said in their help).
5. **Flux is in the code only if gate 1 shows it re-arms notes the picks, the band rule and YIN miss.**
6. Old tails are a stated limit, reported by the bench, not a pass / fail row.

### The gate, tightened

Order: (0) the two gfx-dsp changes on their nulls; (1) control side chain + shaper in gfx-bench; (2)
growl; (3) the Upright by ear. Gate 1's numbers, on Raph's annotated takes and the three DIs:

| Row | Pass |
|---|---|
| Picks re-armed within 10 ms, repeated eighths and sixteenths included | ≥ 98 % |
| False picks | ≤ 1 per 100 notes, none more than 30 dB under the phrase |
| Legato notes re-armed (a second to a fifth) | ≥ 90 %, within 60 / 55 / 50 / 45 ms (E1 / A1 / E2 / A2) |
| T60 per band, fitted −5 … −35 dB | ±15 % of §2.6 |
| Beat depth in = out | ±0.5 dB |
| The late re-arm, blind, `legato` 50 vs 0 | Not heard as a second attack, else legato restarts timers only |

Gate 1 cannot be run without the annotated takes: they are the blocker for the Upright and Muted
models' release, not for coding.

### Cross-cutting

- **gfx-dsp `body`** (moved from gfx-acoustic): no other design of the day proposes it or anything like
  it; not a duplicate of `modal` (§2.7). None of `stepclock`, `nlfilter`, `vowel`, `loudness`,
  `matched::design_closed` is used here.
- **gfx-dsp `PitchJump::set_times`** is new from this review. **gfx-arp** also plans `PitchJump::feed`
  on its own YIN: on a bass lane it meets the same loss under E2 and should set the same times.
  gfx-suppressor's use of `Flux` (energy, not pitch) is the use it is good at.
- **`legato`**, `sens`: gfx-swell's ids, ranges and laws. No step-pattern ids, no clock, no `hold`.
- **Hue**: `#16130f` collides with no hue of the tables nor with the day's others (97 – 110 from the
  mints, the chartreuse and the orange). Its neighbour is the blackwork finish, which no table holds.
  No corrected hue is proposed: the wood range has none to offer (best ΔE 30.6), and a lighter ebony
  falls under 25 from rosewood. Kept, on Raph's eye.
- Motif `fholes` and glyph `upright-bass` (now `bass-sim`) are free (no such `case`, no such glyph; 𝄢 is outside the
  BMP like six existing `uni` values).
- Catalogue version: golem-rack's next, not "v55" (gfx-arp says "v55+"; v52 is current).

### For Raph (each with the reviewer's choice)

1. **Name**: keep "Upright" for the pedal and the crate. Not "Defret" (Zoom's effect name).
2. **Block type id**: `bass-sim` rather than `upright-bass` (recommended). The id is permanent, half
   the presets are not uprights, and it sits beside gfx-acoustic's `acoustic-sim`. The document keeps
   `upright-bass` until you choose; it is one string in the catalogue entry, the presets and the glyph.
   **Decided (Raph, 2026-12-25): `bass-sim`**, written through this document.
3. **One pedal for upright and fretless**: yes. They share every stage but the body, golem.fm picks a
   preset by id (the preset is the instrument), and two blocks would split fourteen presets over two
   near-identical sheets. And drop gfx-acoustic's planned Upright model: yes.
4. **Six models**: keep the six. Muted is the surest and the most asked-for (the 60s thud); Acoustic
   Bass is the weakest case (a scaled guitar body) but costs one table reference.
5. **Category `filter`**: yes (position "input"; not `amp`: a bass amp or DI follows it).
6. **Hue ebony**: keep it if it reads beside gfx-met on the family sheet and on golem's tile; if not,
   the fallback is a spruce amber `#c8a064`, knowingly under the minimum (ΔE 21 from gfx-tape's
   champagne, 29 from the copper).
7. **`legato` default 50** (hammer-ons re-arm, late): keep; decided for good by the blind row of gate 1.
8. **T1's Q** (20 or 12: the boom on A): by ear on the walking line.
9. **Takes to record** (the gate needs them): walking line, repeated eighths and sixteenths on one
   note (fingers and pick), a legato line (hammer-ons, pull-offs, slides, an octave hammer-on), double
   stops, open strings left ringing under fretted notes; notes known to a click; neck and bridge
   pickups.
10. **Pickup distances** of your basses, saddle to pole piece (the table's three x_p are unverified),
    and bass options for `pickup` (`J`, `P`, `MM` appended): later, with those measurements.
11. An upright to measure (phase 2), and MODO BASS 2 or recordings for the listening row.

### What stays open

| Point | Owner |
|---|---|
| Gate 1 on annotated takes (picks first) | golem-fx; Raph for the takes |
| Flux kept or dropped; `DEPTH_CAP_DB` 48 or 24; legato re-arm or timers only | golem-fx, on gate 1 |
| Pitch-relative, fixed or comb formant; does a moving peak read as a mwah | golem-fx (bench), Raph (ear) |
| A0, T1, their Qs, every decay target, the attack and growl tables: voicings | Raph's ear, then frozen; Askenfelt 1982 / 2010 to read if a copy is found |
| Pickup distances and bass `pickup` values | Raph (measurement) |
| CPU measured (YIN + Flux [U]; the body move within 3 %) | golem-fx |
| `depends` with an option list; `low_note`, `pickup`, `pickup_pos` written at insert; block id; catalogue colour on the tile | golem-rack |
| `tools/preset-levels.py` run on the bass DIs before the tag | golem-fx |

## As coded (v0.1.0, 2026-12-25)

Coded by Claude Opus 5.5 from the body and the Review, with Raph's decisions of 2026-12-25: block type
`bass-sim` (not `upright-bass`), one pedal for upright and fretless (gfx-acoustic's planned Upright model
dropped, said in its README), the six models together, category `filter`, hue `#16130f` (kept unless it
fails beside the blackwork pedals on the gallery; fallback `#c8a064`). Reviewer recommendations count as
decided. **Gate 1 blocks the release, not the code.**

**Files.** `src/lib.rs` (PARAMS, the six voicings, K table, the processor: control tick every 32 samples,
growl every 16, law every 8, model / pickup crossfade over two voices, output stage), `src/control.rs` (the
side chain of §2.2), `src/voice.rs` (source, attack shelves, growl peak, the shaper's law, body,
radiation, piezo), `src/bodies.rs` + `data/upright.f32` (the Upright's parametric table and its high-band
kernels, written by `tools/upright_body.py` with gfx-acoustic's fitter), `src/plugin.rs` (VST3, 1 / 1 then
2 / 2, latency 0, read-only meters `gr` and `state`), `src/tests.rs`; `gfx-bench/src/upright.rs` (gate 1 on
files, `gfx-bench upright`, and `--levels`, the K table); `presets/gfx-upright.json`; face, groups, glyph
`bass-sim`, motif `fholes`, hue, rune, `ai.json` entry and rules, gfx-ui bundle and meters.

**gfx-dsp, first** (each on its null): `body` moved out of gfx-acoustic (renders bit-identical, hash
pinned in gfx-acoustic's tests; CPU 513 ns vs 535 before at the defaults, 2,406 vs 2,442 worst: within
3 %); `PitchJump::set_times` (defaults today's constants; gfx-swell, gfx-sustainer, gfx-polysynth render
bit-identical, hashes pinned; the nulls fail at 5 / 5 ms, so they see the times). gfx-arp's use of
`PitchJump` is unchanged at the defaults.

### §9's rows, measured (`cargo test --release -p gfx-upright --no-default-features -- --nocapture`)

On synthetic plucked notes (inharmonic partials, B 2 · 10⁻⁴, a −100 dBFS noise floor), 48 kHz.

| Row | Measured | Pass |
|---|---|---|
| T60 per band (Upright, Gut Upright, Acoustic Bass, Muted; E1 – C3) | per partial inside a band, fitted −5 … −35 dB: worst 0.9 / 10.9 / 12.2 / 10.6 % (bands 0 – 3) over 20 / 37 / 41 / 16 partials | yes |
| Repeated notes (125 / 250 / 500 ms, E1 and A2, every shortening model) | 168 of 168 re-armed in every band within 10 ms | yes |
| Beat depth | 1 dB in, 1.00 out (Upright, 500 – 1,600 Hz band, `decay` 20 so the cap is not reached) | yes |
| Hold, legato, vibrato, louder steps, player's mute, lengthening bound, false picks in tails | as specified | yes |
| Growl | tracks h(t) · f0 within ±10 %, level-independent within 0.5 dB | yes |
| Attack (Fretless) | 2 – 5 kHz in the first 20 ms below −3 dB re the DI; `attack` 0 = the DI times K | yes |
| Slap | only on picks, peak 0.058 on a 0.3 phrase, nothing after | yes |
| Mix | Fretless at 50 %: flat within 0.1 dB at (1 − m) + m · K (the twin) | yes |
| Model switch, block size, rates, bypass, determinism | clickless, bit-identical across blocks, same decays at 44.1 – 192 kHz | yes |
| gfx-bench check | 32 / 32 at 44.1, 48, 96, 192 kHz (latency skipped: the body is a FIR, reported 0) | yes |

### Gate 1 on golem's bass DIs (`gfx-bench upright finger.wav pick.wav sustain.wav`)

No annotations: the pick, false-pick and legato rows are **pending Raph's takes**. What the runner reports:

| DI | Picks (re-pluck detector) | Picks in tails | Legato events (YIN / Flux) | Without Flux | Flux's added re-arms |
|---|---|---|---|---|---|
| finger (8.4 s) | 9 (3) | 1 | 5 (2 / 3) | 2 | 2 |
| pick (8.5 s) | 5 (1) | 0 | 8 (6 / 2) | 6 | 2 |
| sustain (14.1 s) | 4 (1) | 0 | 2 (1 / 1) | 2 | 0 |

T60 / target on the DIs' held notes (median): 0.99 / 1.30 / 1.07 / 0.85 (bands 0 – 3, 9 – 11 notes each;
the worst ratios are notes cut short by the next pluck or the player's mute, not fits). Output re input
over each phrase: within −5 … +8 dB on `pick` (a few −7 … −10 dB dips between notes the detectors did not
re-arm), notes shortened as designed on `sustain`.

- **Flux kept** (the Review's rule 5): on the DIs it re-arms 4 notes the picks, the band rule and YIN
  miss. Its cost is 190 ns / sample; a runtime switch (`Control::use_flux`) lets the gate drop it.
- **`DEPTH_CAP_DB` stays 48**: the fallback (24) is decided on the pick rows, which need the takes.
- **The `pick` DI is the risk**: a picked line at an even level gives 5 picks and 8 legato events in about
  30 notes by eye; the rest keep the previous note's decay. Raph's annotated takes decide.

### Deviations, and why

1. **A re-pluck detector beside `onset::Pick`** (control.rs, `GAP_*`). The design's repeated-note row
   cannot pass with `Pick` alone: W (one period of the lowest note, 27 ms at E1) bridges a 5 ms damping gap,
   and the slope and hold references both still hold the old level, so 168 of 168 re-plucks were missed.
   The detector compares the short level (1 ms maximum) with itself one, two and three periods earlier
   (the held confident f0): a 20 dB dip for 2.5 ms, recovered within 6 dB in W + 15 ms, is a pick; none
   within 90 ms of a pick. Compared at the same phase, a low note's own troughs (30 dB within a period on
   the finger DI at E1) are not dips: a first version against the note level fired 9 false picks there.
2. **The shaper's crossovers are LR8, not LR4** (detection and audio trees). With LR4 the bands' skirts
   carry their neighbours' partials, which decay at the neighbour's rate: the upper bands measured 40 –
   140 % long. LR8 brings every band within 12 %. Cost about 70 ns per tree.
3. **The attack detector** (gfx-dsp `transient`): E_s at 40 ms, sensitivity 0.9 (the design left them to
   the bench).
4. **The slap's level** is read through the burst (strength and phrase level still rise in the note's
   first ms), its peak −12 dB re the phrase at full strength.
5. **K applied per voice, before the comp**, so `mix` 0 is the bypass and `comp` sees the matched level.
   K (dB): Upright −3.9, Gut Upright −2.8, Fretless −0.5, Fretless Flat −0.1, Acoustic Bass −3.2, Muted
   +3.2: every model's defaults within 0.1 LU of bypass (mean of the three DIs, BS.1770). `PIEZO_MATCH`
   1.072 (the piezo voice was 0.6 dB under the body).
6. **Piezo pickup = identity** (the DI is a force already); the Acoustic Bass's second mic channel is
   0.5 + 0.3 · `width`; the Upright's radiation high-pass sits on channel 0 and the difference.
7. **CPU over the estimate**: 0.9 – 1.4 µs / sample mono at defaults (Fretless and Muted 0.9 – 1.2), worst
   2.8 – 3.0 µs / frame in 2 / 2, on a loaded machine (load 5). The control chain alone is 730 ns (Flux
   190, the LR8 tree 118, then YIN, the transient detector and six sliding maxima); the design's 90 – 140
   ns for it was an estimate. Still about 5 – 7 % of a core at 48 kHz; `ai.json` says so.

### Dormant bypass

After v0.1.0, asked by golem-rack after gfx-fuzz ran its circuit bypassed (gfx-bench measured 538 ns
per frame bypassed against 469 playing).
- Once the 10 ms linear crossfade reaches the dry, nothing runs (side chain, voices, bodies, compressor):
  the buffers are left as they are, the output is the input bit for bit 10.0 ms after the switch
  (`tests::dormant`, blocks 32 – 128, L = R and L ≠ R, model and body moved while bypassed). Decided per
  sample. Bypassed 0.8 – 0.9 ns / frame against 550 – 590 on (gfx-bench: 0 vs 494 ns).
- On the way to bypass the knobs hold and no voice crossfade starts; what moves lands on wake.
- Switched on: the knobs land at once, the side chain and the voices restart from rest and run 10 ms
  unheard (`WAKE_MS`, the input faded in over its first half), then the 10 ms crossfade. The restarted
  detectors would take a note already sounding for a pick: their events are swallowed for 60 ms
  (`Control::mute`: no pick, slap, attack shelves or growl sweep). The held note is then played as a
  new one at the pedal's unshaped level, K · DI, and the decay law starts again from there: the
  always-on pedal had lowered a 2 s held sine to the law's depth (−5 dB), and a pedal restarted from
  rest cannot know a note's age. Keeping the side chain running while bypassed would, but it is most of
  the pedal's cost.
- Held note (55 + 110 Hz, −11 dBFS; the gut model, slap 40, piezo 30, comp 30, growl 70): step 0.0030
  (steady 0.0030); below 20 Hz 0.016 against 0.011 for the switch to bypass, and 0.025 for the pedal's own
  switch at that level (decay 0: within 1 dB after 35 ms; thump 0.017). Without the mute and the hold:
  0.056.
- Arrival: while only silence (peak < −50 dBFS) came in since reset, the bypass switches at once and what
  a patch sets lands at once. Golem's arrival (−90 … −60 dBFS floor or DC, the scene, a note): bypassed,
  dormant within the first block; on, worst block ≤ 157 µs at 128 (steady 138 µs); a −40 dBFS floor is
  heard: dormant after the crossfade (10.7 – 12 ms).

### Open

- Gate 1 on Raph's annotated takes (walking line, repeated eighths and sixteenths, legato line, double
  stops, open strings): picks ≥ 98 %, false ≤ 1 / 100, legato ≥ 90 %; then Flux and the depth cap.
- Gate 2 (growl, blind A / B) and gate 3 (does the Upright read as an upright), by ear.
- The late re-arm heard (`legato` 50 vs 0, blind).
- Hue beside gfx-met on the family sheet and golem's tile (fallback `#c8a064`).
- CPU: the sliding maxima's modulo and the decimated YIN are the next places to look.

### What golem-rack must do

Add the catalogue entry of §4 with `"type": "bass-sim"` (its next catalogue version), `roles: ["bass"]`,
the five face params with `exp: true`; write `low_note` from the lane's tuning and `pickup` /
`pickup_pos` from the instrument at insert (setup_only, kept out of scenes and EXP); no key input, no
routing; place it first on a bass lane after the tuner / gate. `depends` with an option list stays a
follow-up (v1 writes none). Meters `gr` and `state` (0 – 3).
