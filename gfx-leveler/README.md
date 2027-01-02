# gfx-leveler

> **Status: CODED v0.1.0, 2026-12-25** (Claude Opus 5.5), from the design below (written by Claude Opus 5.5,
> reviewed the same day by Claude Fable 5.2: the Review at the end, whose decisions override the body). Displayed
> **"GoleM FX Leveler"**, VST3 class id `GoleMFxLevelr001`, proposed golem block **`leveler`**, category
> `dynamics`. **The release to golem's catalogue waits for Raph's three rehearsal takes** (gate §3.4); the
> code, the bench and the plugin are done. Measured on the Rust code (details in **As coded**, at the end):
> - §9's rows on the bench's sung signal: steady state at the target within 0.25 LU from −30 / −18 / −6 LUFS,
>   clamps exact; whole-chain step times within 3.5 % of §2.6's table; phrase catch 0.81 s (−12 dB) and
>   0.35 s (+12 dB) to 90 %; Return, Freeze, transparency (bit-exact), stereo, bypass, determinism as specified;
>   rates within 0.04 dB; gain sidebands −78.6 / −65.8 dBc (defaults / fastest) on a 100 Hz glottal voice.
> - Latency 0. CPU 0.06 µs / sample mean in Voice (worst block 0.7), 0.03 in Level; gfx-bench check 32 / 32
>   in both modes at 44.1 – 192 kHz.
> - The gate's rows, coded as `gfx-bench leveler` on file paths, run on synthetic takes with golem's drum and
>   bass DIs as bleed: the defaults pass at −20 / −21 dB of bleed, fail at −18 (the Loud rehearsal room preset
>   passes), and the preset fails the rise row at −15 dB: the review's figures. Raph's takes are pending.
> - Presets: eleven, none sets `target` or `output` (the build refuses it); the absolute mode of
>   `tools/preset-levels.py` settles every one within +0.0 … +0.9 dB.
>
> This directory holds this document, `src/` and `proto/` (the numpy prototype; it reads local stems that are
> not in the repository).
>
> - **What it is**: a zero-latency gain rider for a live voice. It keeps a singer's level constant as they move
>   toward and away from the mic (10 – 20 dB swings), phrase by phrase. It rides like a hand on a fader, not like a
>   compressor: it measures loudness (ITU-R BS.1770 K-weighting) only while the voice sings, and freezes in the gaps.
> - **A prototype decided the detector** (§1.6; numpy, `proto/`, on a real separated lead
>   vocal with a simulated distance walk and real band bleed). On the worst bleed tried (the band 22 dB under the
>   voice at the mic):
>   - a level-only voice detector was "active" during **28 %** of the pauses, and the gain crept up **57 dB** in
>     total over 3.5 min of song;
>   - with the YIN voicing test and a 40 ms confirmation, that falls to **0.4 %** and **3.8 dB**;
>   - the walk is undone to **1.2 – 1.4 dB median error**;
>   - the review re-ran it at the documented defaults and at louder bleeds: the defaults hold to −22 dB, need
>     `window` 15 at −18 dB, and the Loud rehearsal room preset at −15 dB (Review, Measured);
>   - the 400 ms loudness spread goes from 7.3 dB (walked) back to 6.3 – 6.5 dB (natural: 6.0). The voice's own
>     dynamics stay.
> - **Gate before the release** (§3.4): the same measurement on Raph's own rehearsal voice lane, recorded through
>   golem with the band playing. The DSP, the bench and the plugin are coded before it; the block's release to
>   golem's catalogue and the Voice presets' detection values wait for it.
> - **Hard problems, named**: periodic bleed (bass, guitar, keys) that reaches within 18 dB of the voice; head turns
>   faster than a gentle ride (p95 error 5.5 – 6 dB, at those moments only); the feedback margin a boost costs on a
>   stage with wedges or a PA (§3.5: `boost` defaults to 6 dB); the preset level rule for a pedal whose output is
>   absolute (§6).

golem's **leveler**: the engineer's hand on the vocal fader, in a pedal. In rehearsal and on small stages
there is no engineer riding the vocal. The singer leans in for a verse, backs off for a belted chorus, turns away
to look at the drummer, and the voice level swings by 10 to 20 dB. A compressor flattens syllables and pumps
the bleed, but it does not fix this. The leveler does: it measures how loud the singer is **while singing**,
compares that loudness to a target and moves a slow, bounded gain (+6 / −12 dB by default) to close the gap. It holds that gain through
the pauses, so breaths, room noise and the band's bleed are never turned up.

Who uses it: every singer on a golem voice lane, first. Then anything whose level wanders over seconds:
an acoustic guitar played in front of a mic or on a piezo whose player moves, keys whose patches differ in level,
a bass that changes technique between sections, a talking MC between songs.

The sound: none, ideally. It is a level, not a colour. Within a phrase the voice keeps its accents and its
syllable dynamics. Between phrases and over seconds, it sits at the same loudness.

## 1. State of the art

Survey of 2026-12-25. **[V]** read in a source (linked); **[I]** inference, or not re-checked; **[P]** measured by
this design's prototype (§1.6). Brand names are sound and behaviour references only. None appears in the pedal's
name, parameters or presets.

### 1.1 Plugins: gain riders

| Product | What it does | What we take |
|---|---|---|
| **Waves Vocal Rider** (and Live) [V: [Sound On Sound review](https://www.soundonsound.com/reviews/waves-vocal-rider), [Joseph Nilo, controls explained](https://josephnilo.com/blog/waves-vocal-rider-explained/), [manual via ManualMachine](https://manualmachine.com/waves/vocalrider/18988386-user-manual)] | The reference. It moves its own "Rider fader" instead of a compressor's gain cell, with no colour. **Target** 0 to −42 dBFS (default −21). **Range Min / Max** ±12 dB (default −6 / +6). **Vocal Sensitivity** ±12 dB tells words from noise floor, spill and ambience; a Ride / Idle LED shows it. **Attack** Fast / Slow (default Slow): fast catches word entrances, slow is less conspicuous. A built-in breath algorithm stops breaths from being turned up. **Music Sensitivity** ±12 dB and a sidechain input for the instrumental mix, so the voice is lifted when the band gets louder. **Idle arrow**: the fader's position while no vocal is detected. The Live version adds **Spill** (−12 to −48 dBFS) against stage noise. Automation Write / Read; an output trim | Target, separate boost / cut limits, a voice detector that freezes the ride, a Ride / Idle meter, music-relative target from a key, a fast mode for word entrances (our `catch`), an idle behaviour (our `pause`). Waves gives no time constants [V]: ours are real units |
| **Waves Bass Rider** [I, same family] | The same idea for bass | Confirms the use beyond voice (§10) |
| **iZotope Nectar 3 / 4, Auto-Level** [V: [iZotope Learn, Nectar 3](https://www.izotope.com/en/learn/automatically-set-vocal-levels-with-nectar-3-auto-leveler.html); [SOS on Nectar 4](https://www.soundonsound.com/node/4931710)] | Target (Nectar 3's default target is RMS −8 dB), maximum range, speed, mix, **Strength**; a **Tame Noise** option keeps non-sung noises from being raised | `amount` (Strength: a fraction of the correction); noise and breaths must not be raised |
| **HoRNet AutoGain Pro** [V: [KVR product page](https://www.kvraudio.com/product/hornet-autogain-pro-by-hornet), [Future Music review via PressReader](https://www.pressreader.com/australia/future-music-9629/20190207/283227329351043)] | Target gain level, maximum and minimum, separate attack and release for the main and the **reference** (sidechain) signal, a gate from −60 to 0 dB on the main | A level gate under which nothing is learned; a reference input |
| **MeldaProduction MAutoVolume** [V: [MAutoVolume intro (PDF)](https://develop.meldaproduction.com/download/documentation/MAutoVolume_intro.pdf), [KVR forum](https://www.kvraudio.com/forum/viewtopic.php?p=6786426)] | Speed, range (users set ±24 dB), a **noise floor** set "to catch only the vocal, not breaths", optional look-ahead with peak hold | The absolute floor (`floor`); look-ahead refused (latency) |
| **Sonnox, TC Electronic, Klanghelm, MeterPlugs** [I] | The brief asked about these. No dedicated vocal rider by these makers was found in this survey. TC's broadcast loudness processors and MeterPlugs' meters are loudness *measurement* or broadcast normalisation, not live riding. Klanghelm's dynamics (DC8C, MJUC) are compressors | Nothing to take beyond BS.1770 metering practice |

### 1.2 Broadcast AGC: the gating lesson

Radio processors have ridden program levels for decades. Their **gate** is the key idea for a live voice:

- **Gate and freeze** [V: Omnia 9 / Omnia 11 manuals, [ManualsLib Omnia 11 p. 63](https://www.manualslib.com/manual/728731/Omnia-11.html?page=63), [Omnia 9 p. 71](https://www.manualslib.com/manual/1427177/Omnia-Omnia-9.html?page=71)]. The AGC stops controlling gain when the input drops below a gate threshold. The Omnia 9 has two levels: under the **gate** threshold the release slows by a factor of 3; under the **freeze** threshold it stops. The release speed sets how fast the AGC raises a quiet program.
- **Return to platform** [V: [Omnia 6ex manual, ManualsLib p. 68](https://www.manualslib.com/manual/799025/Omnia-6ex.html?page=68)]. A gated AGC can either freeze its gain at the value it had when the audio fell under the gate, or glide back to a preset level, at an adjustable speed, during long pauses.
- **The trap** [V: [Telos Volt support note](https://docs.telosalliance.com/docs/adjusting-the-volts-wideband-agc-gating)]. An AGC that froze at 7 dB of reduction after a loud passage kept the next quiet intro far too low. Live, the same thing happens when a singer screams into the mic and then starts a ballad: the **cut must be allowed to recover**, and fast at a phrase start (our `catch`).
- **Slow release costs balance** [V: Omnia 11 manual]: extremely slow release loses loudness when program levels drop. The ride time is a compromise, and it belongs on the face.

### 1.3 Automixers and leveling amplifiers (for contrast)

- **Dugan gain sharing** [V: [Wikipedia, Automixer](https://en.wikipedia.org/wiki/Automixer); [Yamaha, theory of automixer operation](https://manual.yamaha.com/pa/mixers/RIVAGE_PM_series/en-US/5462888203.html); [Biamp, gain sharing vs gating](https://support.biamp.com/Tesira/Programming/Gain_Sharing_vs._Gating_Automixer)]. Each input is attenuated, in dB, by the difference between its own level and the sum of all levels, so the total gain stays constant and no mic is fully gated. Yamaha notes that this is *not* a limiter or an auto-level controller. It distributes gain *between* mics; it does not hold one voice at a level. It is useful for golem later, with several singers on several lanes (open question 6). It is not this pedal.
- **Teletronix LA-2A** ("leveling amplifier") [V: gfx-comp's survey]. Its "leveling" is optical compression: a two-stage release (≈ 60 ms, then 1 – 15 s) that depends on how long and hard it worked. It is still a threshold-and-ratio device. It only reduces gain, and it acts on peaks within the syllable. gfx-comp's **Opto** character already covers it.

### 1.4 Literature and standards

- **ITU-R BS.1770-4/5**, *Algorithms to measure audio programme loudness and true-peak audio level* [V: the
  recommendation; per-rate filter design as implemented in [libebur128](https://github.com/jiixyj/libebur128)]:
  - **K-weighting** is two biquads: a high shelf of +4 dB above ≈ 1.68 kHz (head effects) and the RLB high-pass at ≈ 38 Hz;
  - loudness = −0.691 + 10 log10(Σ G_i · z_i), where z_i is each channel's mean square;
  - a 997 Hz sine at 0 dBFS on one channel reads −3.01 LKFS.
- **EBU Tech 3341** (EBU R128 metering) [V: the specification]: **momentary** loudness = 400 ms window,
  **short-term** = 3 s window. Integrated loudness is gated: an absolute gate at −70 LUFS, then a relative gate at
  −10 LU under the ungated level. Our "loudness over active time only" (§2.3) is the same idea, made causal and
  continuous.
- **Giannoulis, Massberg & Reiss**, *Digital Dynamic Range Compressor Design — A Tutorial and Analysis*, JAES 2012
  [V, via gfx-comp]: ballistics in the dB domain after the gain computer. Our ride is smoothed in dB too, but it has
  no static curve.
- **de Cheveigné & Kawahara**, *YIN, a fundamental frequency estimator for speech and music*, JASA 2002 [V: gfx-dsp
  `detect`]: the CMNDF minimum is an aperiodicity measure. YIN uses it as its voicing decision (threshold ≈ 0.1 –
  0.35). It is our voice-activity test.
- **AGC for speech**: the classic voice AGC (telephony, ITU-T G.169 [I]) adapts only during speech and holds the
  gain during silence. This is the design rule taken here.

### 1.5 What players and engineers say [I, from the reviews cited above]

- Riders are praised because they are "not a compressor": no colour, no squash, the transients intact (SOS). The
  criticism is the same in every review: **slow settings let peaks run higher**, fast settings become conspicuous
  (Mix Online, quoted in the Vocal Rider search results). The answer is the usual chain: rider first, then a gentle
  compressor for the peaks. golem chains do exactly that (§5.3).
- **Breaths and spill** are the failure everyone fears: an AGC that turns up the room between phrases. Every
  product has a detector for it (Vocal Sensitivity, Spill, Tame Noise, noise floor, gate). How well each one works is
  undocumented.

### 1.6 What the prototype shows [P]

A numpy model of §2, run offline. Scripts: `proto/lev.py` (the model) and `proto/test2.py` (this table). They read
local copyrighted stems by absolute path; no audio is in the repository, and none may be copied into it. To be
rewritten in gfx-bench on golem's own recordings, §9. The table was measured with `target` −20, `hpf` 80 Hz, a YIN
hop of 32 and the voice 2.8 dB under the target. The review re-ran it at this document's defaults (−18, 100 Hz,
hop 64): walk error 1.27 / 5.3 dB, 0.5 % of pause time, 1.7 dB of rise, the same within 0.3 dB (Review, Measured).

- **Voice**: a real separated lead vocal (rock, 207 s, 44.1 kHz, clean separation).
- **Distance walk** applied to it: a smoothed random walk of ±8 dB (σ 4.2 dB), plus five "head turns" of −12 dB lasting 3 s.
- **Bleed**: the same song's drums, bass, guitar and other stems, set at −22 dB (a loud rehearsal) or −32 dB
  (a quieter one) under the voice's active loudness.
- **Metric**: the leveler is also run on the un-walked voice. The error is ride − (ride on the clean voice − walk),
  taken while the voice sings: how well the walk alone is undone.

| Variant (−22 dB bleed) | Walk error p50 / p95 | 400 ms spread (natural 6.0, walked 7.3) | Active in pauses | Gain rise in pauses (sum) |
|---|---|---|---|---|
| Level gate only (floor, window 18 dB, 40 ms) | 1.33 / 6.39 dB | 6.58 | 27.7 % | 56.7 dB |
| + YIN voicing (CMNDF < 0.35), window 24 dB, no confirmation | 1.38 / 6.05 | 6.66 | 13.1 % | 86.6 |
| + YIN voicing, window 18 dB, no confirmation | 1.44 / 6.11 | 6.65 | 4.7 % | 30.8 |
| **+ YIN voicing, window 18 dB, 40 ms confirmation** | **1.36 / 6.20** | **6.51** | **0.4 %** | **3.8** |
| same, `catch` off | 1.75 / 7.47 | 6.89 | 0.4 % | 5.2 |
| same, `catch` ×4 (the default here) | 1.28 / 5.55 | 6.34 | 0.4 % | 3.1 |
| same, ride time 0.4 s | 1.14 / 5.76 | 6.26 | 0.4 % | 3.3 |
| same, ride time 1.5 s | 1.97 / 7.19 | 6.89 | 0.4 % | 3.9 |
| same, loudness window 0.2 s | 1.18 / 4.90 | 6.26 | 1.3 % | 14.6 |
| same, loudness window 1 s | 2.13 / 8.03 | 6.98 | 0.1 % | 1.3 |

At −32 dB bleed every variant is clean in the pauses (0.0 % active; the level-only gate rises 0.2 dB). The walk
error is the same: 1.2 – 1.4 dB median, 5.4 – 6 dB p95.

Two columns the table does not show, from the same runs [P]:
- **Sung time not counted**: with voicing and the 40 ms confirmation, the detector is active for about **60 %** of
  the sung time (41 % "missed": unvoiced consonants, the 40 ms after each of them, soft tails more than 18 dB
  under V). The ride therefore runs on about 60 % of a phrase, plus the 150 ms hangovers. Every time constant of
  §2.6 counts active time, so on the clock a ride takes about 1.5 times its nominal time.
- **"Gain rise in pauses"** is the sum of the upward moves during pauses, not a drift: the gain is not 3.8 dB
  higher at the end.

What this decides:

1. **Voicing is needed for a loud band, level is enough for a quiet one.** The level gate alone rides the bleed up
   in pauses when the band is within ~20 dB of the voice at the mic: a rehearsal room, a wedge-heavy small stage. The
   YIN test costs little (§3.7) and removes it. `detect` defaults to **Voice**. **Level** stays for instruments,
   where YIN fails on chords (§2.4).
2. **A 40 ms confirmation and an 18 dB window** carry most of the gain: short voiced blips of bass or guitar bleed
   no longer count.
3. **Loudness integrated over active time only** (§2.3) is what keeps the error low at phrase ends. A plain moving
   window would read the falling tail and the silence after it, and boost into the pause.
4. **`catch`** (faster at phrase starts) is the best single improvement on head turns between phrases: p95 drops
   from 7.5 to 5.5 dB.
5. **The remaining p95 (≈ 5.5 – 6 dB) is the head turns inside a phrase**, which a gentle rider follows at its
   ride time (a 12 dB drop: 63 % in 1.6 s, 90 % in 2.7 s of sung time, §2.6). It is the price of transparency, and a compressor after it catches the peaks (§5.3).
6. **The voice's own dynamics survive**: the 400 ms spread returns to 6.3 – 6.5 dB (natural 6.0). A compressor
   that removed the walk would also flatten this.

## 2. Algorithm

### 2.1 Signal flow

```
main in ──────────────────────────────────────────────────────────────────▶ × G(n) ─▶ × output ─▶ out
   │                                                                         ▲
   ├▶ detector: K-weighting ▶ HPF `hpf` ▶ x_d² ─┬▶ fast level L_f (20 ms) ───┐ │
   │                                            └▶ (gated) voice loudness V ◀┤ │
   └▶ YIN voicing (gfx-dsp detect, 70 – 1,000 Hz) ───────────────────────────┤ │
                                                                             ▼ │
                                VAD: L_f > floor · L_f > V − window · voiced · 40 ms ─▶ active a(n)
                                                                             │ │
key in (aux bus) ▶ K-weighting ▶ short-term 3 s ▶ M (music loudness) ────────┤ │
                                                                             ▼ │
       target_eff = target + music · (M + above − target)      g* = clamp(amount · (target_eff − V), −cut, +boost)
                                                                             ▼ │
       ride: g → g* at τ = time (÷ cut_rate when cutting, ÷ catch at phrase starts), only while active ───┘
       freeze / pause (Hold · Return)
```

Everything that decides the gain runs at a **control tick** of n_c = round(fs / 1,500) samples:
29 / 32 / 64 / 128 samples at 44.1 / 48 / 96 / 192 kHz, about 0.67 ms. The applied gain G is interpolated linearly
in linear gain across each tick, sample by sample. The audio path is one multiply. No sample is delayed, so the
**latency is 0**, and no lookahead is offered: a rider gains nothing from 5 ms of lookahead, because its decisions
are about seconds.

### 2.2 The detector signal

- **K-weighting** (BS.1770): the shelf and RLB high-pass, designed at the host's rate from the analog
  prototype, as libebur128 does:
  - shelf f0 = 1,681.974 Hz, G = +3.99984 dB, Q = 0.707175;
  - high-pass f0 = 38.135 Hz, Q = 0.500327.

  At 48 kHz this reproduces the standard's coefficient table to < 10⁻⁶; at every other rate it is the same analog
  response. Biquads in f64 (gfx-dsp numerics policy: a 38 Hz pole at 192 kHz).
- **`hpf`**: a 2nd-order Butterworth high-pass on the detector only (default **100 Hz**, 0 = off). Its job is the
  **proximity effect**: a cardioid mic a few cm from the mouth lifts 100 – 200 Hz by 10 dB or more [I: standard
  cardioid behaviour]. Without the cut, a singer who leans in reads louder in the lows than they sound. It also
  keeps plosive thumps and handling noise out of the level. The audio path is never filtered.
- **Stereo** (2 / 2): the detector is the **mean** of the two channels' K-weighted mean squares, so dual mono
  reads the same as mono. BS.1770 *sums* the channels, which would read dual mono +3 dB louder. The deviation is
  stated so that the `target` means the same on a mono and a stereo lane. YIN reads (L + R) / 2. One gain for both
  channels.

### 2.3 Levels: fast level and voice loudness over active time

Per tick, p = the mean of x_d² over the tick's samples.

- **Fast level** L_f (for the voice detector): a one-pole on p with τ = 20 ms, then L_f = −0.691 + 10 log10(·).
  20 ms is a syllable's scale; it ripples on a low male voice (≈ 100 Hz: 2 periods per τ), but ripple is harmless
  here because L_f only feeds a comparison with margins of dB.
- **Voice loudness** V, the quantity the rider levels: a one-pole mean square P whose clock **runs only while the
  voice is active**:

  if a(n): P ← P + (1 − e^(−n_c / (fs · τ_V))) · (p − P), with τ_V = `integ` / k_catch;
  otherwise P is held.
  V = −0.691 + 10 log10(P).

  - `integ` is this **time constant**, default **400 ms** (the value the prototype ran). A rectangular window of
    length T and a one-pole of τ = T / 2 have the same equivalent noise bandwidth, so τ = 400 ms averages like an
    **800 ms** window: twice EBU's 400 ms "momentary" window, which would be `integ` 200 ms. (The key's τ = 1.5 s
    for a 3 s window, §2.8, uses the same rule.) The prototype compared both: 200 ms follows head turns better
    (p95 4.9 dB) and lets three times more bleed in (1.3 % of pause time), so 400 ms stays. It is causal, cheap,
    and needs no ring buffer.
  - The average is taken on the **mean square**, so it reads a rise much faster than a fall: after a +12 dB step V
    has moved 63 % of the way (in dB) in 0.15 s, after a −12 dB step in 0.85 s (0.38 τ and 2.1 τ). The leveler
    therefore sees "too loud" about five times sooner than "too quiet", before `cut_rate` adds its own factor.
    This is wanted (§2.6), and it is why the times of §2.6 and §9 are given for the whole chain, not per stage.
  - This is the continuous, causal form of BS.1770's gating: silence never enters the average, so the end of a
    phrase is not diluted into a falsely quiet reading, and the rider does not boost into the gap (§1.6, point 3).
  - At reset, P = the target's mean square, so V = target and the gain starts at 0 dB.

### 2.4 Voice activity (VAD): the hard problem

A tick is **active** when all of the following hold:

1. **Absolute floor**: L_f > `floor` (default −50 LUFS). Below it, nothing is voice: room tone, hiss, a muted
   channel.
2. **Relative window**: L_f > V − `window` (default **18 dB**). Bleed and room sound at the mic are usually more
   than 18 dB under the singer [P: 0.4 % false activity at −22 dB bleed]. This test follows the singer: when they
   back off over seconds, V follows them down and the window with it. A sudden 15 dB drop still passes an 18 dB
   window.
3. **Voiced** (`detect` = Voice): the last YIN analysis has CMNDF_min < c_v, with
   c_v = 0.15 + 0.40 · `voicing` (default 50 % → 0.35, gfx-dsp `detect`'s own UNVOICED limit). In the code's
   terms: `clarity()` > 1 − c_v **and** `period_hz()` inside 70 – 1,000 Hz. `hz()` is not used: its voicing limit
   is the constant 0.35, and it also rejects a minimum on the edge of the lag range, which `clarity()` alone
   does not (a drifting rumble can have its minimum at the longest lag). In silence `clarity()` is 0. gfx-dsp's
   `PitchDetector` is used:
   - `prepare_range(fs, 70, 1,000, harmonic_lock = false)` covers voices from a low bass voice to a soprano's top.
   - Decimation to ~12 kHz, then one analysis every **64** decimated samples (5.3 ms; `set_hop(64)`). A VAD does
     not need 2.7 ms, and this halves the cost. Measured in the review: hop 64 against 32 changes the false
     activity from 0.4 to 0.5 % and nothing else.
   - A voicing decision describes the last W + τ_max ≈ 29 ms. With the 40 ms confirmation, a phrase is counted
     from 40 – 70 ms after it starts.
   - The lag range already excludes bass notes under 70 Hz (E1 to C♯2) when their fundamental reaches the mic:
     no lag in range is a period of such a note.
   - Its own silence floor is set to `floor` − 10 dB.

   Breaths, fricatives (s, f, sh), drum and cymbal bleed and room noise are aperiodic: CMNDF_min ≥ 0.5 [I: YIN
   paper, aperiodicity]. They never count. Vowels and voiced consonants count. `detect` = Level skips this test,
   and YIN does not run.
4. **Confirmation**: the three tests above must hold for **40 ms** in a row (fixed) before a tick counts. It
   removes voiced blips of bleed: a bass note's attack, a guitar stab [P: false activity 4.7 % → 0.4 %].

**State** = active, with a 150 ms hangover for the meter only. A hangover does not update V. The ride also stops,
except to finish the step already computed: the gain keeps moving toward the g* it had, for at most 150 ms, then
holds.

**What the VAD cannot do** (stated for golem.fm and the review):
- Periodic bleed (bass, guitar, keys) loud enough to sit within `window` of the voice, while the singer is
  silent, counts as voice. The gain then moves toward that bleed's level, at the ride speed and within the limits.
  Remedies, in order: a gate or expander before the leveler (§5.3), `window` 12 – 15 dB, `floor` above the bleed,
  `voicing` lower. Measured (Review): at −18 dB of bleed `window` 15 restores the −22 dB figures; at −15 dB it
  takes the Loud rehearsal room preset (`window` 15, `voicing` 35 %, `floor` −40); at −12 dB nothing here does.
- **Lock-out.** The window is measured from V, and V moves only while active. A voice that stays more than
  `window` under V is therefore not counted, and V cannot come down to it. On a real voice this is not permanent,
  because its louder syllables reach the window and pull V down. Measured (Review): a section sung 22 dB quieter
  is followed (40 % of its sung time counted, against 60 % elsewhere); from reset (V = `target`), a voice 20 dB under the target is counted at its first
  phrase, and a voice 25 dB under the target only after **30 s**. The remedy is the setup, not the detector: the
  `target` belongs near the singer's level (golem's Learn, §5.2), and a lane that far under it needs more input
  gain than any `boost` gives. No automatic re-acquisition is added: the two rules tried in the review (drop V to
  the signal after 0.25 – 0.4 s of voiced sound under the window) fired on bleed and cost 20 dB of gain rise; with
  0.6 s or more they never fired at all in these runs. A sustained solo note bleeding into the mic is
  exactly what the window must keep out.
- In Voice mode, unvoiced passages are ignored: whispering, a spoken aside in a whisper, growls and screams
  without pitch (fry, false-chord screams are largely aperiodic [I]). The gain holds through them, which is safe,
  but a screamed section that moved closer is not cut by the leveler. That is the comp's or the limiter's job.
  For harsh-vocal bands, `detect` = Level (preset "Clean and harsh vocals", §6).
- Chords on guitar or keys are weakly periodic to YIN. On instruments, use Level.

### 2.5 The gain target

- **Target**: `target` in LUFS (K-weighted, momentary-like), default **−18 LUFS**. golem already uses −18 LUFS:
  every NAM head plays at that loudness (`~/golem/docs/nam-play-level.md` [V]).
  A voice levelled to it sits with the guitars at their default level. This is the default only: the normal setup
  is golem's Learn, which writes the singer's own loudness into `target` (§5.2, review's decision), so that the
  block does not move the lane's level and the ride starts centred.
- **Music follow** (key, §2.8): target_eff = target + `music` · (M + `above` − target), so 0 % = the absolute target
  and 100 % = `above` LU over the band's short-term loudness M. target_eff is clamped to −40 … −6 LUFS.
- **Correction**: g* = clamp(`amount` · (target_eff − V), −`cut`, +`boost`).
  - `amount` 100 % = full levelling within the limits. 50 % halves every deviation, like a 2 : 1 ratio around the
    target, but on the slow loudness, not on peaks.
  - `boost` and `cut` are separate (0 – 24 dB, default **6 / 12**): a singer who is often too quiet in the room
    needs more boost than cut, and the opposite for a shouter. The boost defaults lower than the cut because
    every dB of boost is a dB of feedback margin (§3.5); the prototype loses little with it (p95 5.7 against
    5.4 dB with the voice 4.8 dB under the target). 6 dB is also the reference rider's default range (§1.1).

### 2.6 The ride

Per tick, while the voice is active (or during the 150 ms hangover):

g ← g + (1 − e^(−n_c / (fs · τ))) · (g* − g)

- τ = `time` (default **700 ms**), divided by `cut_rate` (default 200 %, i.e. twice as fast) when g* < g. Cuts
  are faster because a singer who suddenly leans in is a danger to ears and to the wedges; a slow boost is safe.
- **Phrase catch**: after ≥ 600 ms of inactivity, the loudness uses τ_V / k for the first **400 ms** of active
  time and the ride uses τ / k for the first **800 ms**, with k = 1 + 5 · `catch` (default 60 % → k = 4). The
  first syllables of a new phrase find the singer's new distance quickly; then the rider becomes gentle again.
  This is the "Fast attack catches word entrances" of the riders (§1.1), applied only where it is safe
  [P: p95 7.5 → 5.5 dB]. The ride's catch lasts twice the loudness's (review): with 400 ms for both, V arrives at
  the new level just as the ride slows down again, and a phrase 12 dB quieter is 90 % corrected only after
  1.45 s; with 800 ms it takes 0.73 s, and the prototype's error falls a little at no cost in the pauses
  (p50 1.25 → 1.18 dB, p95 5.4 → 5.0 dB at −22 dB of bleed; unchanged at −15 dB).
- **Floors**: the catch never brings τ or τ_V under **50 ms**, whatever `time`, `integ`, `cut_rate` and `catch`.
- **What the whole chain does** (V then the ride, computed for a level step that stays; times in active time):

  | Level step | No catch: 63 % / 90 % | In the catch (k = 4): 63 % / 90 % |
  |---|---|---|
  | −12 dB (needs boost) | 1.59 s / 2.65 s | 0.40 s / 0.73 s |
  | −6 dB | 1.35 s / 2.38 s | 0.34 s / 0.62 s |
  | +6 dB (needs cut) | 0.66 s / 1.28 s | 0.17 s / 0.32 s |
  | +12 dB | 0.57 s / 1.16 s | 0.14 s / 0.29 s |

  At the defaults a cut is therefore 2 to 2.8 times faster than a boost of the same size:
  `cut_rate` and the mean-square reading (§2.3) both work that way. `time` alone describes the ride's own
  stage (a jump of g*, as when `target` moves).
- **Inactive**: g holds (Hold), or, with `pause` = **Return**, after 4 s of inactivity g glides to 0 dB at
  2 dB / s: the broadcast "return to platform" (§1.2). V is left as it is, so the next phrase's g* is the old
  phrase's, and `catch` corrects it within 400 ms. Return suits an MC who walks away between songs and comes back
  shouting; Hold suits a song.
- **`freeze`** (gesture, footswitch): while on, g and V hold whatever the input does. Use it for a section to sing
  off-mic on purpose, a scream, a harmonica solo into the vocal mic. Releasing it resumes from the held state.
- The applied gain is G = 10^(g / 20); when g = 0 and `output` = 0 dB the multiply is skipped, so the output is the
  input bit for bit (bench: transparency).
- **Bandwidth of the gain**: at the defaults the fastest τ is 700 / 2 / 4 = 88 ms (a cut in the catch), with
  τ_V = 100 ms. The ripple of V at a low voice's pitch (100 Hz, a pulse-like waveform, the worst case) then puts
  sidebands at −83 dBc, and −107 dBc outside the catch (review, computed). Without the 50 ms floors the fastest
  legal setting (`time` 100 ms, `cut_rate` 400 %, `catch` 100 %: τ = 4 ms, τ_V = 17 ms) would give −42 dBc for the
  first 400 ms of each phrase, which is audible roughness on a bass voice; with the floors it is −72 dBc. There
  is no oversampling: the gain moves far below audio rate.

### 2.7 Output, meters, bypass

- `output`: −12 … +12 dB after the ride, 20 ms smoothing, EXP rule (contract). It is the pedal's level parameter
  for preset levelling and the singer's own volume on an expression pedal, after levelling.
- **Meters** (read-only parameters, golem's nih-plug fork):
  - `ride`: the applied gain, −24 … +24 dB, bipolar. It is the moving fader golem can draw;
  - `loud`: V, the voice loudness the rider is levelling, −70 … 0 LUFS. golem's **learn** action reads it (§5.2);
  - `state`: voice active 0 / 1 (shared id), the Ride / Idle light.

  No `gr`: the gain goes both ways, and `gr` means reduction in the contract.
- **Bypass**: `bypass` (VST3 `kIsBypass`), a 10 ms gain crossfade, as gfx-ducker ships. While bypassed, the
  detector, VAD and ride keep running, so the gain is right the moment the pedal is engaged. No tail. This holds
  where the host keeps processing a bypassed plugin (Ardour drives the parameter). REAPER stops processing a
  plugin it bypasses itself: there the pedal resumes from the state it had, and the phrase catch corrects it. The
  leveler has no tail, so golem need not switch it by its parameter.
- **Reset**: V = target, g = 0, the YIN state cleared, the key's M = unknown (music follow inert until the key
  has been above −60 LUFS for 3 s). Deterministic: no random source.

### 2.8 Key input (music follow)

- **Layouts**: main 1 / 1 first, 2 / 2 second, each with a key **auxiliary bus** of 1 or 2 channels, exactly as
  gfx-gate, gfx-met and gfx-ducker (contract: the key is a separate aux bus). `Effect::process_with_key` already
  exists in gfx-dsp (gfx-ducker).
- **M** = the key's K-weighted short-term loudness: a one-pole of τ = 1.5 s, the same bandwidth as EBU's 3 s
  window. Its clock runs only while the key's fast level is above −60 LUFS. With no key ever seen, `music` is
  inert (target_eff = target), whatever its value.
- **The key must not contain the voice.** If it does (a main-mix key), a louder voice raises M, M raises the
  target and the target raises the voice: a loop whose gain is `music` times the voice's share of the key. A band
  sum without this lane has none.
- What it gives: in a loud chorus the band's M rises 4 – 6 LU and the voice's target follows, by `music` %, so the
  voice stays `above` LU over the band instead of drowning. This is Waves' Music Sensitivity (§1.1), expressed as a
  voice-over-music offset in LU, a unit golem.fm can reason about.
- **What golem must route**: the band, never the lane's own DI. The only key golem routes today is the lane's DI
  (`key: true` blocks, `~/golem/docs/golem-fx-sheet.md` §4). A leveler keyed by its own voice
  would raise its target with the voice and stop levelling. So the engine table must **not** flag `leveler`
  `key: true` until `key_from` exists (gfx-ducker §6, item 2: `lane:<id>` or `service:backing`; a sum of the band's
  lanes is item 2 extended, open question 5). Until then, the Key group is documented as "needs a band key" and
  every preset has `music` 0.

### 2.9 Sample rates, smoothing, clicks

- All time constants are in seconds, converted with the tick: identical trajectories at 44.1 – 192 kHz (bench:
  within 0.1 dB).
- YIN decimates by gfx-dsp's own rule (fs / 12 kHz rounded: 4 / 4 / 8 / 16).
- Structural switches (`detect`, `pause`) change decisions, not audio. They need no crossfade, because the gain
  itself is always smooth.
- Float parameters (`target`, `boost`, `cut`, `amount`, `window`, `floor`) feed decisions, so they need no audio
  smoothing: a jump in g* is followed at the ride time.

### 2.10 CPU

Per mono sample at 48 kHz, estimated:

| Part | Cost |
|---|---|
| K-weighting + HPF (3 f64 biquads) | ~15 flops |
| Mean square, gain interpolation, the multiply | ~5 |
| Per tick (1 / 32): logs, exps, VAD logic | ~3 amortised |
| YIN at 12 kHz, W = τ_max ≈ 172, hop 64: 172 × 172 ≈ 30 k multiply-adds per analysis, one analysis per 256 host samples | ~115 multiply-adds per sample |
| Total, Voice | ≈ **0.1 – 0.25 µs** (scalar to auto-vectorised) |
| Total, Level | ≈ 0.03 µs |

Light: well under the 5 µs budget, like gfx-ducker (38 ns) and gfx-deesser (0.16 µs).

## 3. Hard problems and the gate

### 3.1 Periodic bleed within the window
See §2.4. Measured as acceptable at −22 dB bleed [P]. The review measured the louder cases on the same song
(false activity in pauses / summed gain rise over 3.45 min, at the defaults): −18 dB 1.1 % / 7.4 dB, −15 dB
2.1 % / 22 dB, −12 dB 4.3 % / 44 dB. `window` 15 brings −18 dB back to 0.5 % / 2.0 dB; the Loud rehearsal room
preset brings −15 dB to 0.1 % / 2.3 dB, at the price of counting less of the voice (58 % of sung time not
counted, p95 8.5 dB). So the defaults are good to about −20 dB of bleed, the preset to −15 dB, and a singer who
is not 15 dB above the band at their own mic needs a gate before the leveler or a closer mic. Bench and
prototype gate below.

### 3.2 Gentle versus fast
A ride time of 700 ms follows a 12 dB head turn away inside a phrase in 1.6 s (63 %) and 2.7 s (90 %) of sung
time, and a 12 dB lean-in in 0.6 s and 1.2 s (§2.6). That is by design. The compressor after it handles the
peaks. `catch` handles phrase starts.

### 3.3 The level rule for presets
A leveler's output loudness is its target, not its input plus a constant. See §6.

### 3.4 Prototype gate (tightened by the review)

**What the gate blocks.** The prototype already decided the algorithm on a real voice with real bleed, so the
Rust DSP, the bench and the plugin are coded now. The gate blocks the **release** of the block to golem's
catalogue and the freezing of the Voice presets' detection values (`window`, `voicing`, `floor`).

**The takes** (Raph, at a rehearsal, the voice lane recorded dry through golem at the lane's usual gain, mono,
48 kHz, the band playing as loud as usual, the PA or wedges as usual):
1. one song, the singer moving normally;
2. the same song, the singer moving on purpose (leaning in, backing off, turning away);
3. the same song without singing, or its intro and breaks: the bleed alone, 30 s or more.

The recordings stay out of the repository. The prototype (`proto/`, rewritten on these files) must show:

| Measure | Pass |
|---|---|
| Bleed level (take 3 against the sung loudness of take 1) | reported in dB; it decides which row of §3.1 applies |
| False activity in pauses (pauses marked by hand) | ≤ 1 % of pause time at the defaults; if not, ≤ 1 % with the Loud rehearsal room preset, and that preset's detection values become the default preset's |
| Gain rise in pauses | ≤ 1 dB per minute of song, summed (the prototype: 0.5 – 1.0 at −22 dB) |
| Sung time counted | ≥ 50 % of the sung time (the prototype: 60 %; the Loud room preset: 42 %, accepted for that preset only) |
| Start | from reset, the first phrase is counted within its first second |
| Levelling (take 2) | the voice's 3 s loudness spread, output ≤ 0.75 × the input's, and ≤ 1 dB above take 1's levelled spread (the prototype: 3.08 against 4.50 walked, and 2.52 for the still voice) |
| Listening (Raph), through the PA as well as on headphones | "the vocal stays in front, I don't hear it work", and no howl that the bypass does not also give |

If the false activity fails with both settings, remedies in this order, each designed only if needed:
1. a **voice range** for YIN (`set_range`, no allocation): a tenor or a woman's voice can start at 110 or 160 Hz,
   which puts most bass notes outside the lags searched (an enum added at the end of the Detection group);
2. a harmonic-to-noise or spectral-flatness test on the 300 Hz – 3 kHz band, alongside YIN;
3. the key (bleed correlated with the band's key is not voice), once golem routes one.

### 3.5 A boost is feedback margin

On a stage with wedges or a PA in the room, the leveler's gain is inside the loop mic → speaker → mic. A boost
of n dB takes n dB from the margin before a howl, exactly when the singer has stepped back and the mic hears
more of the room. Plugins that ride a recorded track do not have this problem; a live rider does, and it is why
`boost` defaults to 6 dB and `cut` to 12 dB. A howl is periodic and loud, so the detector takes it for a voice:
above the target it is cut (good), under the target it is boosted (bad). Rules:
- with wedges or a PA: `boost` ≤ 6 dB, and gfx-suppressor **before** the leveler (§5.3);
- with in-ears or headphones (golem's rehearsal use): any `boost`;
- golem.fm is told so (§7).

### 3.6 The bleed rides with the voice

The gain applies to everything the mic hears. When the singer backs off 8 dB, the drums in the vocal mic come up
8 dB with the voice, as they would under an engineer's hand. In the prototype the bleed in the pauses comes out
2.4 dB louder on average. Nothing in a single-input rider avoids this; the gate or expander before it (§5.3)
reduces it in the gaps.

## 4. Parameters

New block: no catalogue ids to keep. Ids follow the suite's vocabulary where the meaning is the same: `hpf`
(gfx-gate, gfx-ducker, gfx-met: detector low cut), `floor` (none yet), `amount` (gfx-mbcomp's, gfx-geq's),
`detect` (gfx-deesser's detection mode), `freeze` (the bool gesture of gfx-vocoder, gfx-stretch and gfx-grains),
`output`, `bypass`, `state`. The ride time is **`time`** (ms), not `speed` as first drafted: a `speed` of 2,500
that is slower than a `speed` of 300 would mislead anyone who reads a preset, and ids are permanent. `window` is
already three different things in the suite (gfx-pitch-classic, gfx-glitch, gfx-spectralcomp), so it is not a
shared id; here it is a level margin in dB. Ids not taken on purpose:
- `thresh`: there is no threshold above which something happens;
- `range`: the range is two-sided (`boost`, `cut`);
- `attack` / `release`: in compressor language, "attack" means the gain goes down. The ride goes both ways, hence
  `time` and `cut_rate`;
- `mix`: a parallel blend of a gain is just a smaller gain (`amount`).

All ranges are linear (contract). The "Curve" column is display only. No default depends on another parameter.
Enums grow only at the end.

### 4.1 Front panel (face)

| id | Name | Type | Range | Default | Unit | Curve | Smooth | EXP | Role |
|---|---|---|---|---|---|---|---|---|---|
| `target` | Target | f | −40 – −6 | −18 | LUFS | lin | — (decision) | | Loudness the voice is held at while singing (K-weighted, ~400 ms) |
| `time` | Ride Time | f | 100 – 5,000 | 700 | ms | log | — | | Time constant of the fader's move toward the target. Short = tight, long = transparent |
| `boost` | Max Boost | f | 0 – 24 | 6 | dB | lin | — | | Most it will raise a quiet voice. With wedges or a PA, each dB is a dB less before feedback |
| `cut` | Max Cut | f | 0 – 24 | 12 | dB | lin | — | | Most it will lower a loud voice |
| `detect` | Detect | e | Voice · Level | Voice | — | — | — | | Voice: rides only on pitched, sung sound (ignores breaths, noise, drum bleed). Level: on any sound above the floor (instruments) |
| `freeze` | Freeze | b | off / on | off | — | — | — | | **Gesture**: hold the current gain (sing off-mic, scream, harmonica). Never stored on |

Six controls: four knobs, one selector, one toggle, like gfx-ducker's face.

### 4.2 Expert

| id | Name | Type | Range | Default | Unit | Curve | Smooth | EXP | Group | Role |
|---|---|---|---|---|---|---|---|---|---|---|
| `amount` | Amount | f | 0 – 100 | 100 | % | lin | — | | Ride | Share of the gap to the target that is corrected (50 % ≈ 2 : 1 around the target) |
| `cut_rate` | Cut Speed | f | 100 – 400 | 200 | % | lin | — | | Ride | Cuts ride this many times faster than boosts (100 % = the same) |
| `catch` | Phrase Catch | f | 0 – 100 | 60 | % | lin | — | | Ride | After a pause, the start of a phrase rides up to 6× faster (60 % = 4×): 0.4 s for the loudness, 0.8 s for the gain |
| `pause` | In Pauses | e | Hold · Return | Hold | — | — | — | | Ride | Hold the gain in the gaps, or glide back to 0 dB after 4 s of silence |
| `integ` | Loudness Time | f | 100 – 3,000 | 400 | ms | log | — | | Detection | Time constant of the voice loudness, counted in singing time only (200 ms ≈ the 400 ms "momentary" window) |
| `window` | Voice Window | f | 6 – 40 | 18 | dB | lin | — | | Detection | Sound more than this far under the voice is not voice (bleed, room) |
| `floor` | Floor | f | −80 – −20 | −50 | LUFS | lin | — | | Detection | Nothing under this level is voice |
| `voicing` | Voicing | f | 0 – 100 | 50 | % | lin | — | | Detection | How pitched a sound must be to count (Voice). Lower = stricter, against loud bleed |
| `hpf` | Detector Low Cut | f | 0 – 500 | 100 | Hz | log | — | | Detection | High-pass on the measurement only: ignores proximity bass and plosives (0 = off) |
| `music` | Music Follow | f | 0 – 100 | 0 | % | lin | — | | Key | With a band key: how much the target follows the band's loudness. Inert without a key |
| `above` | Over the Band | f | −12 – +12 | +3 | LU | lin | — | | Key | With `music` at 100 %: the voice's loudness relative to the band's |
| `output` | Output | f | −12 – +12 | 0 | dB | lin | 20 ms / EXP rule | ✓ | Output | Level after the ride |
| `bypass` | Bypass | b | off / on | off | — | — | 10 ms crossfade | | Output | VST3 bypass |

Expert groups (`visuals/data/groups.json`), none with a Custom switch (the leveler has no model to unlock):
- **Ride**: `amount`, `cut_rate`, `catch`, `pause`;
- **Detection**: `integ`, `window`, `floor`, `voicing`, `hpf`;
- **Key**: `music`, `above`;
- **Output**: `output`, `bypass`.

`depends`: `voicing` greyed unless `detect` = Voice; `above` greyed while `music` = 0 is not expressible (the
builder knows only `equals`), so it is left active.

### 4.3 Meters (read-only)

| id | Name | Range | Unit | Role |
|---|---|---|---|---|
| `ride` | Ride | −24 – +24 | dB | The gain applied now (the fader) |
| `loud` | Voice Loudness | −70 – 0 | LUFS | The singing loudness being levelled (held in pauses) |
| `state` | Voice | 0 / 1 | — | 1 while voice is detected (Ride), 0 when holding (Idle) |

### 4.4 Gestures and setup

- `freeze`: `gesture: true` (groups.json `gestures`). It defaults off, is never stored on in a preset or a scene,
  and is never put on EXP. golem's foot mode: latched or momentary, both meaningful.
- **EXP**: `output` only. EXP on `target` was rejected: the ride would follow it at 700 ms, which feels broken
  under a foot.
- `setup_only`: none. No parameter changes latency. `hpf`, `floor` and `window` are typically set once per room,
  but they are safe in scenes.
- **To check on the bench** (contract): `target`, `floor` and `output` have negative minimums, and `above` is
  bipolar. Check plain ↔ normalized in REAPER and Ardour.

## 5. golem integration

### 5.1 Catalogue entry (proposal, `~/golem/library/catalog/effects.json`)

```json
{
  "type": "leveler",
  "name": "Leveler",
  "category": "dynamics",
  "engine": "plugin",
  "plugin": "VST3: GoleM FX Leveler (GoleM)",
  "short": "Level",
  "color": "#4a5a6e",
  "roles": ["voice", "guitar", "bass", "keys"],
  "params": [
    {"id": "target", "name": "Target", "min": -40, "max": -6, "default": -18, "unit": "LUFS", "fmt": 1},
    {"id": "time", "name": "Ride Time", "min": 100, "max": 5000, "default": 700, "unit": "ms", "fmt": 0},
    {"id": "boost", "name": "Max Boost", "min": 0, "max": 24, "default": 6, "unit": "dB", "fmt": 1},
    {"id": "cut", "name": "Max Cut", "min": 0, "max": 24, "default": 12, "unit": "dB", "fmt": 1},
    {"id": "detect", "name": "Detect", "type": "enum", "options": ["Voice", "Level"], "default": "Voice"},
    {"id": "freeze", "name": "Freeze", "type": "bool", "default": false}
  ],
  "note": "golem-fx leveler: a slow gain rider that holds a voice at a target loudness as the singer moves on the mic (+6 / -12 dB by default), measuring only while they sing and holding the gain in the gaps. Not a compressor: place it after the gate (and the feedback suppressor) and before the de-esser and the compressor. Its output level is its Target, whatever comes in: set Target near the singer's own loudness (the Voice Loudness meter). With wedges or a PA keep Max Boost at 6 dB or less: a boost is feedback margin. Detect Level for instruments. Freeze holds the gain (gesture). Music Follow (expert) needs a band key, not routed yet.",
  "quarantine": "golem-fx only: no original plugin plays this block. Offered where golem-fx plays it (Golem Engine, or REAPER with the plugin installed); elsewhere out of the drawer, the AI vocabulary and the compile."
}
```

There are no `exp: true` knobs on the face; `output` (expert) is EXP-capable through the descriptor. It goes in
`role_blocks` for voice (and keeps the guitar / bass / keys roles through their categories).

### 5.2 What golem-rack must do

1. Add the catalogue entry and the engine table row (**no `key: true`** until `key_from` exists, §2.8).
2. Show the meters: `ride` as a small moving fader on the block, `state` as a Ride / Idle light. Both come from the
   read-only parameters, as `gr` and `state` do for the gate.
3. **Learn target**: a UI action, like the gate's "learn threshold". While the singer sings a phrase at their
   normal distance, golem reads `loud` for 5 s of `state` = 1 and writes `target` = that loudness (review's
   decision: inserting the leveler then does not move the lane's level, the ride is centred in its range, and
   the detector starts in its window, §2.4). The lane's level stays the business of the lane's gain and of the
   blocks after the leveler; `output` is not written by Learn. The plugin cannot write its own parameters
   reliably, so learn is golem's job. Until Learn exists, the user reads `loud` on the sheet and sets `target`
   by hand. Without either, the detector still starts for a lane within 20 dB of the target (§2.4); a lane more
   than 6 dB under it keeps the boost on its limit.
4. Later: `key_from` with a band sum, for music follow (gfx-ducker §6, item 2).
5. Foot mode for `freeze` (latched; momentary when the foot chip sends releases).

### 5.3 What golem.fm's AI must know: leveler vs compressor

| | gfx-leveler | gfx-comp |
|---|---|---|
| Reacts to | The **singing loudness** over ~0.4 s, measured only while voice is present | Every peak or syllable above a threshold, in 1 – 300 ms |
| Direction | Up **and** down, toward a target | Down only (plus fixed makeup) |
| Static curve | None: any steady level ends at the target, within ±boost / cut | thresh / ratio / knee |
| In pauses | Holds the gain (never raises breaths or bleed) | Releases to 0 dB of reduction: the makeup raises bleed and breaths |
| Within a phrase | Leaves accents and syllables alone | Flattens them (that is its job) |
| Sound | None | A character (Clean, Bus, FET, Opto, Pedal) |
| Fixes | The singer moving on the mic, a quiet verse vs a belted chorus, patch level differences | Peaks, sustain, attack shape, "glue" |

**Typical voice chain**: gate (or gfx-gate as a gentle expander) → feedback suppressor (gfx-suppressor, when the
mic feeds a PA) → **leveler** → de-esser → dynamic EQ (gfx-dyneq) → pitch correction → compressor → EQ / effects →
limiter.
- **Suppressor before the leveler**: the suppressor tells a howl from a note by how a peak's level moves over
  50 ms; a gain that moves before it would blur that test. After it, the leveler rides a voice whose howls are
  already notched. The leveler's boost still raises the loop gain (§3.5).
- **Gate first**: it keeps bleed out of the leveler's pauses. But a gate's absolute threshold must be low enough for
  the singer at their farthest; a 2 : 1 – 4 : 1 expander is safer than a hard gate in front of a leveler.
- **Leveler before the de-esser**: gfx-deesser's detection is relative, so either order works. Before is
  consistent: every later block sees a constant level.
- **Leveler before the compressor**: the comp's threshold now holds all night. The comp does less work, at gentler
  settings (ratio 2 – 3, a few dB of reduction).
- **Never two levelers in series**, and never after the compressor. A leveler after a fast comp levels a signal
  that is already flattened, and it boosts the comp's released pauses.

Other neighbours, so the AI does not confuse them:
- **gfx-limiter**: a ceiling for peaks; it goes at the end, after the leveler.
- **gfx-ducker**: lowers one signal when *another* plays. The leveler holds *one* signal at a level.
- **gfx-swell**: fades each note in. A leveler after a swell boosts the fade-ins: avoid that order, or use a slow
  `time`.
- **gfx-spectralcomp**, **gfx-mbcomp**, **gfx-dyneq**: per band, driven by each band's level over
  milliseconds; they change the tone when a band gets loud. The leveler changes no tone. They go after it, where
  their thresholds meet a constant level.
- **gfx-sustainer**, **gfx-transient**: they shape a note (its tail, its attack). The leveler never acts inside
  a note.
- **gfx-gate**, **gfx-met**: decide open or closed. The leveler decides how loud.

## 6. Factory presets (for `presets/gfx-leveler.json`)

**Levelling rule (review's decision).** A leveler's output loudness is its `target`, whatever comes in. So
"loudness re the bypass" is not a property of a preset: it is `target` minus the lane's level, and
`tools/preset-levels.py` on golem's DIs would print that difference, the same for every preset, and flag them
all. The rule for a pedal whose output level is absolute:

1. **A preset carries no level.** Every factory preset leaves `target` and `output` at their defaults (−18 LUFS,
   0 dB) and does not list them. The lane's level is set once per lane, by `target` (golem's Learn, §5.2), not
   by the choice of a preset: switching presets never moves the level. At coding, `build-descriptors.py`
   refuses a gfx-leveler preset that sets `target` or `output`.
2. **`level_db` 0 means**: on an input that already sits at the target, the output is the input within ±2 dB
   on average. This is what golem.fm's rule `level-matched-presets` needs: no volume block to compensate.
3. **The check before a tag**: `preset-levels.py` gets an "absolute" mode for this crate (to write at coding).
   It renders the DI and measures Δ = out − in, scales the DI by the sum of the Δ so far and renders again, up
   to four passes; the last Δ must be within ±2 dB. The DI then sits where the pedal puts it, and what is
   checked is that the preset holds it there (a Δ that never settles means a preset that pumps or creeps).
4. **DIs**: the Voice presets on Raph's rehearsal take (§3.4, take 1; gfx-bench has no voice DI), the Level
   presets on golem's guitar DIs (`clean`, `funk`) and bass DIs (`~/golem/library/di-refs/bass`). Keys exist
   as MIDI only: that preset is checked on a rendered patch or released with its `notes` saying it was not.
5. One line to add to `presets/README.md` at coding: "A pedal whose output level is absolute (gfx-leveler):
   presets leave its level parameters at their defaults, and `level_db` is measured on an input at the target."

Every preset has `freeze` off (gesture) and `music` 0. The preset for the band key is not shipped until golem
routes one (below): a preset whose `desc` promises what the block cannot do yet would be picked by golem.fm.

```json
[
  {"id": "live-lead-vocal", "type": "leveler", "name": "Live lead vocal",
   "desc": "Holds a lead vocal at its target loudness as the singer moves, up to +6 / -12 dB; holds the gain in the gaps",
   "inst": "voice", "genres": ["rock", "pop", "folk"], "subgenres": ["pop-rock", "indie-rock", "singer-songwriter"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": ["subtle"], "default": true,
   "params": {"time": 700, "boost": 6, "cut": 12, "detect": "Voice", "amount": 100, "cut_rate": 200,
              "catch": 60, "pause": "Hold", "integ": 400, "window": 18, "floor": -50, "voicing": 50, "hpf": 100},
   "notes": "The prototype's defaults: 0.5 % false activity at -22 dB of band bleed, 1.3 dB median walk error. Boost 6: safe with wedges"},

  {"id": "mic-wanderer", "type": "leveler", "name": "Mic wanderer",
   "desc": "Wider, quicker ride for a singer who moves a lot: up to 12 dB of boost, phrase starts caught 5.5 times faster",
   "inst": "voice", "genres": ["rock", "punk", "pop"], "subgenres": ["garage-rock", "punk-rock", "indie-rock"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": [], "default": false,
   "params": {"time": 450, "boost": 12, "cut": 15, "catch": 90, "cut_rate": 250},
   "notes": "Faster ride and catch trade transparency for following head turns (prototype p95 5.8 dB at 0.4 s). 12 dB of boost: in-ears or a PA with margin"},

  {"id": "transparent-rider", "type": "leveler", "name": "Transparent rider",
   "desc": "Corrects 60 % of the level drift, slowly, within 6 dB: an engineer's light hand on the fader",
   "inst": "voice", "genres": ["jazz", "folk", "pop"], "subgenres": ["vocal-jazz", "contemporary-folk", "singer-songwriter"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
   "params": {"time": 1500, "boost": 6, "cut": 6, "amount": 60, "catch": 40},
   "notes": "For trained singers who work the mic on purpose: their moves are reduced, not erased"},

  {"id": "loud-room-rehearsal", "type": "leveler", "name": "Loud rehearsal room",
   "desc": "Strict voice detection for a mic full of band bleed: pitched voice only, 15 dB window, high floor",
   "inst": "voice", "genres": ["rock", "metal", "punk"], "subgenres": ["hard-rock", "alternative-rock", "punk-rock"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": [], "default": false,
   "params": {"boost": 9, "cut": 12, "window": 15, "floor": -40, "voicing": 35, "hpf": 150},
   "notes": "Measured at -15 dB of bleed: 0.1 % false activity (defaults 2.1 %), 42 % of sung time counted. Put a gate before it"},

  {"id": "backing-vocals", "type": "leveler", "name": "Backing vocal mic",
   "desc": "Gentle levelling for a backing singer who steps in and out: slow ride, returns to 0 dB in long gaps",
   "inst": "voice", "genres": ["pop", "rock", "rnb"], "subgenres": ["pop-rock", "classic-soul", "dance-pop"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
   "params": {"time": 1200, "boost": 9, "cut": 9, "amount": 80, "pause": "Return"},
   "notes": "Return: a backing mic sits unused for minutes; the next entry starts from 0 dB, not a stale boost"},

  {"id": "rap-in-hand", "type": "leveler", "name": "Handheld rap mic",
   "desc": "Fast ride for rapid delivery with the mic in hand: 300 ms ride, quick cuts when it comes to the mouth",
   "inst": "voice", "genres": ["hip-hop"], "subgenres": ["boom-bap", "hardcore-hip-hop", "east-coast-hip-hop"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": ["tight"], "default": false,
   "params": {"time": 300, "boost": 12, "cut": 15, "cut_rate": 300, "catch": 80, "integ": 250},
   "notes": "Rap is dense and close-miked: shorter loudness window and ride, the comp after it does the rest"},

  {"id": "clean-and-harsh", "type": "leveler", "name": "Clean and harsh vocals",
   "desc": "Level detection so screams count too: rides clean and harsh parts alike, cuts fast, boosts little",
   "inst": "voice", "genres": ["metal", "punk"], "subgenres": ["metalcore", "post-hardcore", "nu-metal"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": ["aggressive"], "default": false,
   "params": {"detect": "Level", "boost": 6, "cut": 15, "cut_rate": 400, "window": 15, "floor": -40, "hpf": 150},
   "notes": "Voice mode ignores unpitched screams; Level sees them. Use with a gate before it: Level rides any bleed"},

  {"id": "mc-between-songs", "type": "leveler", "name": "Talking between songs",
   "desc": "Speech levelling for announcements: quick catch, returns to 0 dB when the talking stops",
   "inst": "voice", "genres": ["other", "pop", "rock"], "subgenres": ["spoken-word"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": [], "default": false,
   "params": {"time": 500, "boost": 9, "cut": 12, "catch": 100, "pause": "Return", "integ": 300},
   "notes": "Speech is less voiced than singing: Voice mode still works on its vowels"},

  {"id": "acoustic-rider", "type": "leveler", "name": "Acoustic guitar rider",
   "desc": "Slow level riding for a miked or piezo acoustic: strumming and picking sit at one level, 8 dB either way",
   "inst": "guitar", "genres": ["folk", "pop", "rock"], "subgenres": ["contemporary-folk", "singer-songwriter", "folk-rock"],
   "gain": "clean", "use": "rhythm", "refs": [], "level_db": 0, "tags": ["subtle"], "default": true,
   "params": {"detect": "Level", "time": 1500, "boost": 8, "cut": 8, "amount": 80, "window": 24, "floor": -55, "hpf": 80, "integ": 800},
   "notes": "Level mode: YIN misreads chords as unvoiced. A long window keeps strum accents"},

  {"id": "bass-section-rider", "type": "leveler", "name": "Bass section rider",
   "desc": "Evens bass level between fingers, pick and slap sections over seconds, never note by note",
   "inst": "bass", "genres": ["rock", "rnb", "pop"], "subgenres": ["funk", "pop-rock", "hard-rock"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": ["subtle"], "default": true,
   "params": {"detect": "Level", "time": 2000, "boost": 6, "cut": 6, "amount": 70, "integ": 1500, "hpf": 0, "window": 24, "floor": -55},
   "notes": "Detector low cut off: the bass's lows are its level. 1.5 s window: sections, not notes"},

  {"id": "keys-patch-leveler", "type": "leveler", "name": "Keys patch leveler",
   "desc": "Brings keyboard patches of different loudness to one level over a couple of seconds",
   "inst": "keys", "genres": ["pop", "rock", "electronic"], "subgenres": ["synth-pop", "pop-rock", "electropop"],
   "gain": "any", "use": "utility", "refs": [], "level_db": 0, "tags": [], "default": true,
   "params": {"detect": "Level", "time": 2500, "boost": 9, "cut": 9, "amount": 80, "integ": 1500, "hpf": 40, "window": 30, "floor": -60},
   "notes": "Slow enough to keep a pad swell and a stab's accent; patch changes level out in 2 - 5 s"}
]
```

Eleven presets. Checked in the review against `presets/README.md` and `presets/genres.json`: every genre and
sub-genre id exists in its family, names ≤ 40 and descs ≤ 120 characters, one default per (type, inst), every
value in range. `refs` are empty on purpose: these are utility settings, and no source documents a band's rider
settings.

**To add when golem routes a band key** (`key_from`, §2.8), not before: `voice-over-band`, "Voice over the band
(key)", `music` 70, `above` 3, desc "With a band key: keeps the voice 3 LU over the band's loudness, so it rises
with a loud chorus".

## 7. golem.fm AI guide entry (`visuals/data/ai.json`)

```json
"gfx-leveler": {
  "purpose": "Zero-latency gain rider: holds a voice (or instrument) at a target loudness as the singer moves on the mic, measuring only while they sing; not a compressor.",
  "roles": ["voice", "guitar", "bass", "keys"],
  "position": "input",
  "position_note": "voice: gate, suppressor, leveler, de-esser, pitch correction, comp; never after a comp, never two in series",
  "pairs_well_with": [
    {"id": "gfx-gate", "why": "before it, as a gentle expander: keeps bleed out of the leveler's pauses"},
    {"id": "gfx-comp", "why": "after it: the comp's threshold holds all night and only catches peaks"},
    {"id": "gfx-deesser", "why": "after it; relative detection works either way, after keeps the chain level"},
    {"id": "gfx-limiter", "why": "at the end of the voice chain for the peaks a slow rider lets through"},
    {"id": "gfx-suppressor", "why": "before it when the mic feeds a PA: the leveler's boost is feedback margin"}
  ],
  "avoid": [
    {"id": "gfx-swell", "why": "after a swell it boosts the fade-ins and undoes them"}
  ],
  "cpu": "light",
  "cpu_note": "estimate, 48 kHz mono: 0.1 - 0.25 µs/sample in Voice (YIN), 0.03 in Level",
  "setup_only": []
}
```

Also add `gfx-leveler` to the rules `presets-by-id` and `level-matched-presets` (`applies_to`; true in the sense
of §6: no preset is louder than another, and none needs a volume block). It does not go in
`setup-only-not-in-scenes`, because it has no setup-only parameter. `avoid` holds only pedals that should not
share a lane in that order; gfx-mbcomp was an ordering note and is in `position_note`'s chain instead. Two rules
to add (review):
- `{"id": "leveler-before-comp", "text": "On a voice lane with both, place gfx-leveler before gfx-comp; never place a leveler after a compressor, and never two levelers on a lane.", "applies_to": ["gfx-leveler", "gfx-comp"]}`;
- `{"id": "leveler-not-a-comp", "text": "gfx-leveler evens a voice over seconds and adds no sustain, punch or colour; for those use gfx-comp. Use both on a live vocal: leveler first.", "applies_to": ["gfx-leveler", "gfx-comp"]}`.

## 8. Visuals

- **Category `dynamics`**, family slate `#4a5a6e`, rune light the family's `#5fb0ff` (`RUNE_LIGHT.dynamics`).
- **Finish: anodized** (`CRATE_FINISH['gfx-leveler'] = 'anodized'`), no crate hue. Like gfx-swell, it is the
  gentle, transparent member of a family whose finish says "aggressive" (thrash). On a voice lane it sits next to
  gfx-deesser and gfx-comp, both thrash slate, and the finish tells it apart at tile size before the motif does.
  Kept by the review. gfx-swell is the other anodized slate pedal: it has its own rune light (`#ffd0dc`), the
  leveler keeps the family's `#5fb0ff`, and the two motifs differ (a rise to a plateau against paired humps),
  so the two do not read alike. No hue is added: `visuals/js/golem-pedals.js` gives the crate the family slate
  through `METAL_HUE.dynamics`, and none of today's seven new hues touches it.
- **Motif `rider`** (new case in `motifParts`). Same band and slots as `swells` / `dips` / `spikes`, so the
  family's envelope motifs line up:
  - a faint baseline at y0 = H − 40 across the width (opacity .4);
  - four slots of width sw = W / 4, w = sw − 4, x0 = k · sw + 2. In each, the **input phrase** is a faint hump
    (opacity .35): `M x0 y0 Q x0+.15w yIn_k  x0+.3w yIn_k  H x0+.7w  Q x0+.85w yIn_k  x0+w y0`, with heights above the
    baseline of 6, 18, 11 and 3 px for k = 0 – 3 (a singer leaning in and out);
  - the **output phrase**, bold (full opacity), the same hump at one height yOut = y0 − 11 in all four slots;
  - between them, at x0 + .5w, a short arrow from the input hump's top toward yOut: up where the input is lower,
    down where it is higher, with a 2 px chevron (opacity .6). The slot with the 11 px hump draws no arrow;
  - on anodized everything is engraved. It reads "uneven phrases in, even phrases out", unlike `swells` (rise to a
    plateau), `dips` (hung from a top line) and `clamp` (the comp's jaws).
- **Face** (`visuals/data/faces.json`):

  ```json
  "gfx-leveler": {"name": "Leveler", "blocks": ["leveler"], "knobs": ["target", "time", "boost", "cut"],
                  "selectors": ["detect"], "toggles": ["freeze"], "category": "dynamics"}
  ```
- **Glyph** (`visuals/data/glyphs.json`, key `leveler`, label "Leveler", uni `≑`): a fader slot and cap. A wavy
  level comes in from the left and leaves flat on the right:

  ```json
  "leveler": {"label": "Leveler", "uni": "≑",
    "svg": "<path d='M12 3v18' opacity='.45'/><path d='M9.5 10h5v4h-5z'/><path d='M2 8.5C4 8.5 4 16 6 16S8 12 9.5 12'/><path d='M14.5 12H22'/>"}
  ```
  It is distinct from `comp` (arrows onto a line), `limiter` (a ceiling), `gate` (a square step), `ducker` (a dip
  and recovery) and `volume` (the boost's triangle).
- No maker's livery, logo or trademark. "Rider" is avoided in the displayed name, because it would evoke one
  product (§1.1).

## 9. gfx-bench: the definition of "done"

**gfx-bench options**: the common checks run in both `detect` modes. Common signals are guitar: in Voice mode the
leveler mostly holds on them, which is a valid check of the hold. Add a **sung test signal** generator, so the
bench does not depend on a recording: a glottal pulse train through three formant resonators (/a/, /i/, /u/),
f0 110 / 220 Hz with 5 Hz vibrato, phrases 2 – 4 s, pauses 1 – 3 s, breaths (band-passed noise 500 Hz – 4 kHz,
300 ms, −12 dB re the voice) between phrases.

| Check | Signal | Pass |
|---|---|---|
| K-weighting | sines 20 Hz – 20 kHz, 44.1 / 48 / 96 / 192 kHz | within 0.1 dB of the 48 kHz table's response at the same frequency (the review's numpy check: 0.005 dB at 44.1 kHz, 0.026 at 96, 0.038 at 192); 48 kHz coefficients within 10⁻⁶ of the standard's table (numpy: 10⁻¹⁵) |
| Loudness calibration | 997 Hz sine at −20 dBFS peak, mono, `detect` Level, `hpf` 0 and 100 Hz | `loud` = −23.01 ± 0.05 LUFS (−3.01 LKFS at 0 dBFS); the same at 2 / 2 with L = R |
| Steady state | sung signal at −30 / −18 / −6 LUFS | output loudness while singing = target ± 0.3 LU while \|target − input\| ≤ the limit; clamped exactly at `boost` / `cut` beyond |
| Amount | input 10 dB under target, `amount` 50 % | the ride settles at +5.0 ± 0.2 dB |
| Ride stage | `target` stepped by ±6 dB during a held sung note, `catch` 0 | `ride` reaches 63 % of the step within `time` ± 10 % (boost) and `time` / `cut_rate` ± 10 % (cut) |
| Whole chain | a ±12 dB and a ±6 dB level step inside a held sung note, `catch` 0, `boost` and `cut` 24 | 63 % and 90 % times within 15 % of §2.6's table (−12 dB: 1.59 / 2.65 s; +12 dB: 0.57 / 1.16 s) |
| Phrase catch | 2 s pause, then a held sung note 12 dB quieter or louder, `boost` 24 | 90 % of the correction within 0.73 s + 0.1 s (quieter) and 0.29 s + 0.1 s (louder) at the defaults; no catch: 2.65 s and 1.16 s |
| Lock-out | from reset, the sung signal 20 dB and 25 dB under the target | 20 dB: `state` 1 within the first phrase. 25 dB: reported (the prototype: 30 s on a real voice; the synthetic voice may never pass, which is the documented limit) |
| Hold in pauses | phrases with 3 s pauses of (a) pink noise at −45 LUFS, (b) breaths, (c) a drum loop 22 dB under the voice | `ride` moves ≤ 0.5 dB during each pause; `state` 0 for ≥ 98 % of pause time |
| Periodic bleed | pauses filled with a bass line (E1 – G2, with its harmonics) 22 dB under the voice; then 15 dB under with the Loud rehearsal room preset | `state` 0 for ≥ 95 % of pause time in both (the honest limit: reported, not hidden) |
| Return | `pause` Return, 10 s pause after a +10 dB ride | `ride` starts falling at 4 s, 2 dB / s, reaches 0 |
| Freeze | `freeze` on during a −12 dB step | `ride` unchanged ± 0.01 dB |
| Transparency | any signal, `amount` 0, `output` 0 dB | bit-identical output |
| Gain sidebands | a 100 Hz pulse train (the low voice's worst case), `detect` Level, a 12 dB cut in the catch | AM products ≤ −75 dBc at the defaults; ≤ −65 dBc at `time` 100 ms, `cut_rate` 400 %, `catch` 100 % (the 50 ms floors) |
| Rates | the sung signal at 44.1 – 192 kHz | `ride` trajectories within 0.1 dB of each other |
| Music follow | key = pink noise stepping +6 LU, `music` 100 %, `above` +3 | target_eff follows to M + 3 ± 0.3 LU, at τ 1.5 s; no key → no effect |
| Stereo | L = R | `ride` identical to mono; L ≠ R: one gain |
| Bypass | toggle while riding | 10 ms crossfade, no click (common checks), the gain right at once on engage |
| Determinism | two renders | strict null |
| CPU | 48 kHz mono | Voice ≤ 0.4 µs / sample, Level ≤ 0.1 µs, as a mean; the worst block is reported (a YIN analysis of ~30 k multiply-adds lands in one block out of eight at 32 samples) |
| Presets | each factory preset, the absolute mode of `preset-levels.py` (§6) | the last Δ within ±2 dB; no preset sets `target`, `output` or `freeze` |

**Listening renders** (`gfx-bench apps gfx-leveler`, one per Applications row):
- The maintainer's sung phrase (gfx-golem's listening voice) with a synthetic distance walk, A / B against bypass
  and against gfx-comp Opto set to the same average reduction.
- Raph's rehearsal voice lane (§3.4, to record).
- golem's clean / funk guitar DIs in Level mode; the bass DIs when they exist.

## 10. Applications

| Use | Settings to start from | Feature that matters |
|---|---|---|
| **Lead vocal in rehearsal**: the singer leans in, backs off, turns to the drummer | Live lead vocal (defaults), then gfx-comp Clean ratio 3, 3 – 4 dB | Active-time loudness and hold in gaps: the level is fixed, breaths and bleed are not raised |
| **Loud room**: the band 15 – 22 dB under the voice at the mic | Loud rehearsal room: `window` 15, `floor` −40, `voicing` 35 %, a gfx-gate expander 3 : 1 before | Voicing + 40 ms confirmation: no ride on the bass between lines |
| **A singer who moves a lot** | Mic wanderer: `time` 450, `catch` 90 %, `boost` 12 (more on in-ears) | Phrase catch: the first syllable after a pause finds the new distance |
| **Trained singer working the mic** | Transparent rider: `amount` 60 %, `time` 1.5 s | Amount: their mic technique is reduced, not erased |
| **Metalcore, clean and screamed parts** | Clean and harsh vocals: `detect` Level, `cut_rate` 400 % | Level mode sees screams; fast cuts protect the wedges |
| **MC between songs** | Talking between songs: `pause` Return, `catch` 100 % | Return to 0 dB after long silences, so a shouted "thank you" is not boosted |
| **Freeze for a moment** | Any preset, `freeze` on the footswitch | Sing off-mic on purpose, a harmonica into the vocal mic, a scream: the gain holds |
| **Voice over the band** (when golem routes a band key; no preset until then) | `music` 70 %, `above` +3 | Music follow: the voice rises with a loud chorus |
| **Acoustic guitar on a mic** | Acoustic guitar rider: Level, `time` 1.5 s, `integ` 800 ms | Slow loudness, chords allowed (Level) |
| **Bass sections** | Bass section rider: Level, `hpf` 0, `integ` 1.5 s | Evens sections (fingers vs slap) without touching notes |
| **Keys patches** | Keys patch leveler: Level, `time` 2.5 s | Patch levels converge, swells and stabs survive |
| **Setting up** | Sing a normal phrase, golem's Learn reads `loud` and writes `target` (by hand until Learn exists) | The `loud` meter is the singer's real loudness; the leveler then changes nothing when the singer does not move |
| **Small stage with wedges** | Live lead vocal as it is (`boost` 6), gfx-suppressor before it | A boost is feedback margin (§3.5) |

## 11. gfx-dsp: reused and new

- **Reused** (each checked against the code in the review): `detect::PitchDetector` (`prepare_range` with
  `harmonic_lock` false, `set_hop`, `set_floor`, `clarity`, `period_hz`; later `set_range`),
  `sidechain::ScFilter` for `hpf` (the Butterworth high-pass of gfx-ducker and gfx-transient, off
  under 10 Hz, so `hpf` 0 = off as specified), `smooth` / `exp_smooth` (output), `Effect::process_with_key`
  (`effect.rs`; gfx-gate and gfx-ducker implement it), the ducker's aux-bus layouts in `plugin.rs`.
- **New module `loudness`** (proposed for gfx-dsp, since there is no K-weighting there today; gfx-bassdi computes
  one in its tests only):
  - `KWeighting`: the two BS.1770 stages designed per rate, f64;
  - `MeanSquare`: a one-pole mean square with a time constant and a **gate** (the clock runs only when told),
    and `lufs()`. The key's short-term loudness is the same struct with τ = 1.5 s: no third type.

  No duplicate (review): no gfx-dsp module and none of the six other designs of 2026-12-25 computes a K-weighted
  loudness. `sidechain::Phrase` is a peak held 5 s, another quantity. gfx-bassdi's and gfx-radio's tests carry an
  SVF approximation of K-weighting (1,681 Hz, +4 dB); their stored tables were fitted with it, so they are left
  as they are. Later users: gfx-bench's level checks (today in Python), a loudness meter block.
- The VAD stays in the crate until a second user appears (gfx-dsp rule: a module moves once its interface is
  settled).

## 12. Open questions — answered by the review

1. **Target default, or learned?** Both: −18 LUFS stays the default, and golem's Learn writes `target` from the
   `loud` meter as the normal setup (§5.2). golem does not pin `target` at insert without a Learn: it has no
   measurement of the voice yet at that moment.
2. **The preset level rule**: settled in §6. A preset carries no level, `level_db` 0 is measured on an input at
   the target, `preset-levels.py` gets an absolute mode.
3. **A second voicing test up front?** No. YIN with the confirmation is enough to −22 dB of bleed at the defaults
   and to −15 dB with the Loud rehearsal room preset (§3.1). The remedies wait for Raph's take (§3.4), and the
   first one is a voice range for YIN, cheaper than a spectral test.
4. **`catch` 60 %**: kept. By ear on the listening renders; the bench cannot answer it.
5. **`key_from: band`**: yes, worth asking golem-rack, as "the sum of the other lanes' outputs", never the main
   mix (§2.8: a key that contains the voice makes a loop). Not needed for the first release.
6. **Several singers**: a gain-sharing automixer is a golem service, not this pedal. Noted for the roadmap.
7. **AI rule "leveler before comp"**: a rule, with a second one that tells the leveler from a compressor (§7).
8. **Finish**: anodized slate, kept (§8).

For Raph: see the Review's recommendations.

## Review (Fable 5.2, 2026-12-25)

**Verdict: build it.** The design is right where vocal riders are usually wrong: it measures loudness only while
the voice sings, it decides "voice" by pitch and not by level, and it says what it cannot do. The prototype is
real (a separated lead vocal, real band stems as bleed) and its table reproduces. Nothing in the algorithm had
to be replaced. The review corrected the numbers that describe the ride (several were per-stage figures given as
whole-chain figures, and three bench rows could not pass), measured the cases the draft left open (louder bleed,
a coarser YIN hop, the lock-out of the relative window), settled the preset level rule, and added the one live
risk the draft did not name: on a stage, a boost is feedback margin.

| | |
|---|---|
| **Verdict** | Strong after fixes. Code the DSP, the bench and the plugin now; release to golem's catalogue after Raph's rehearsal take passes §3.4 |
| **Rivals** | Waves Vocal Rider Live, Nectar's Auto-Level and MAutoVolume in live use. It is the only one of them with zero latency, real units and a pitch-based voice test that is documented and measured. It does not rival them on a recorded track, where lookahead and written automation win; that is not golem's use |
| **Main risk** | Periodic bleed within 18 dB of the voice in a loud rehearsal room (measured: the defaults fail from −18 dB, the Loud rehearsal room preset holds to −15 dB). Second: feedback with wedges when the boost is raised |

Read for the facts: `proto/` (all five scripts), `gfx-dsp/src/detect.rs`, `sidechain.rs`, `effect.rs`,
`gfx-ducker/src/plugin.rs`, `tools/preset-levels.py`, `presets/README.md` and `genres.json`, `visuals/data`
(`ai.json`, `glyphs.json`, `faces.json`, `groups.json`, `descriptors.json`), `visuals/js/golem-pedals.js`,
golem's `effects.json`, `docs/nam-play-level.md` and `docs/golem-fx-sheet.md`, and the six other designs of the
day. The prototype was re-run under the 3 GB cap and extended with scratch scripts (not kept: they read the
same local stems). Tag **[R]** = measured or computed in this review.

### Measured [R]

Same voice, walk and stems as §1.6; hop 64, `target` −18, `hpf` 100 Hz, `catch` 60 %, `boost` 12 unless said.
"Rise" is the summed upward gain moves in pauses over the 3.45 min.

| Question | Result |
|---|---|
| Does the designer's table reproduce? | Yes, to the last digit (`proto/test2.py −22`) |
| At this document's defaults instead of the prototype's (−20, 80 Hz, hop 32)? | Walk error 1.27 / 5.30 dB (p50 / p95), false activity 0.5 % of pause time, rise 1.7 dB. Hop 64 against 32: 0.5 against 0.4 %, nothing else moves |
| How much of the sung time is counted? | 60 % (41 % "missed" in the prototype's own print, not reported in the draft); 42 – 53 % with the Loud rehearsal room preset |
| Louder bleed, defaults | −18 dB: 1.1 %, rise 7.4 dB, p95 6.4. −15 dB: 2.1 %, 22 dB, 7.9. −12 dB: 4.3 %, 44 dB, 8.7 |
| Louder bleed, `window` 15 | −18 dB: 0.5 %, 2.0 dB. −15 dB: 1.0 %, 7.4 dB |
| Louder bleed, the Loud rehearsal room preset | −18 dB: 0.0 %, 0.0 dB. −15 dB: 0.1 %, 2.3 dB (p95 8.5 dB, 58 % of sung time not counted) |
| `detect` Level on a voice with bleed | 22 % of pause time at −22 dB, 40 % at −18, 76 % at −15: only behind a gate |
| Lock-out from reset (V = target) | Voice 12 and 20 dB under the target: counted at the first phrase (2.1 s into the file, as at 0 dB). 25 dB under: first counted after 30.7 s |
| Lock-out inside a song (a 50 s section sung 22 dB quieter) | None: 40 % of the section's sung time counted, the ride at its +12 dB limit throughout |
| Automatic re-acquisition (V dropped to the signal after T of voiced sound under the window) | T 0.25 – 0.4 s: fires 1 – 2 times on bleed, rise 22 – 46 dB. T ≥ 0.6 s: never fires. Rejected |
| A longer catch for the ride (0.8 s, the loudness staying at 0.4 s) | −22 dB: 1.18 / 5.03 dB against 1.25 / 5.39, rise 2.9 against 3.6 dB. −15 dB: 1.30 / 7.95 against 1.41 / 7.94. Adopted |
| `boost` 6 instead of 12 (voice at the target on average) | 1.26 / 5.72 dB against 1.25 / 5.39; rise 1.4 against 3.6 dB |
| The gate's "3 s spread ≤ half the input's" on the prototype itself | Not met: 4.50 dB walked → 3.08 levelled (0.68 ×); the still voice levelled 2.52; natural 3.24. The gate now asks 0.75 × |
| Whole-chain step times at the defaults (computed) | −12 dB: 63 % in 1.59 s, 90 % in 2.65 s. +12 dB: 0.57 s and 1.16 s. In the catch as drafted, a 12 dB quieter phrase: 90 % in 1.45 s; as adopted: 0.73 s |
| K-weighting per rate (numpy, the libebur128 design) | 48 kHz coefficients equal the standard's table to 10⁻¹⁵; other rates within 0.005 – 0.038 dB of it from 20 Hz to 20 kHz; a 997 Hz sine at 0 dBFS reads −3.010 |
| Gain sidebands from V's ripple, 100 Hz pulse-like voice (computed) | Defaults −107 dBc, in the catch −83 dBc; fastest legal settings as drafted −42 dBc; with 50 ms floors −72 dBc |
| CPU claim | Consistent with the code: one analysis is W × τ_max = 173 × 173 ≈ 30 k multiply-adds every 256 samples at 48 kHz, 117 per sample, the order of gfx-correct's estimate for the same detector (6.7 M per second). Not measurable before code |

### Errors corrected

| # | What | Why |
|---|---|---|
| 1 | **`integ` 400 ms is not the "momentary" window** (§2.3, §4.2). It is a time constant, equal in bandwidth to an 800 ms window; the display name is now "Loudness Time" | The draft's own rule (τ = T / 2, used correctly for the key's 3 s) gives 200 ms for momentary. The value stays 400 ms: it is what the prototype measured |
| 2 | **The ride times were per-stage figures** (§2.6, §3.2, bench). "90 % of a 12 dB head turn in ~1.5 s" is 2.65 s; the bench's "63 % within `time`" is 1.59 s for a drop and 0.57 s for a rise | The loudness stage is in series with the ride, and a mean square reads a rise five times sooner than a fall. Bench rows rewritten: one for the ride stage alone (a `target` step), one for the whole chain |
| 3 | **Bench "Phrase catch: 90 % within 0.6 s" could not pass** (1.45 s as drafted) | The ride fell back to 700 ms at the moment V arrived. The ride's catch now lasts 0.8 s: 0.73 s, measured better on the prototype as well |
| 4 | **Gate "3 s spread ≤ half the input's" was not met by the prototype** (0.68 ×) | A rider leaves the song's own dynamics, by design. Now 0.75 × and "≤ 1 dB above the still take" |
| 5 | **"Negligible sidebands" at the fastest legal setting** (τ 4 ms): −42 dBc on a low voice | 50 ms floors on τ and τ_V in the catch; the bench row uses a 100 Hz pulse train instead of a 1 kHz sine, which could not show it |
| 6 | **`speed` in ms renamed `time`** everywhere (parameters, catalogue, face, presets) | A larger "speed" that is slower misleads; ids are permanent |
| 7 | **Voiced test stated on the real API**: `clarity()` and `period_hz()`, not `hz()` | `hz()` uses the constant 0.35 limit, so `voicing` would have done nothing above 50 %; `clarity()` alone accepts a minimum on the edge of the lag range |
| 8 | **Preset `voice-over-band` removed** until golem routes a band key | Its desc promised what the block cannot do; golem.fm picks presets by desc |
| 9 | "Mic wanderer" desc "phrase starts caught in 0.2 s" | Not a figure the law gives; now "5.5 times faster" (k at `catch` 90 %) |
| 10 | "This directory holds this document only"; the scripts "in the session's scratch directory" | `proto/` holds them. They read local stems by absolute path; no audio is in the repository |
| 11 | `hpf` reuse named `svf` / biquads; `ShortTerm` as a third type; the reuse list named gfx-gate for the filter | `sidechain::ScFilter` is that filter (gfx-ducker, gfx-transient); the short-term loudness is `MeanSquare` with τ 1.5 s |
| 12 | ai.json `avoid` gfx-mbcomp | An ordering note, not an incompatibility |

### Gaps added

1. **Feedback margin** (§3.5): `boost` default 12 → **6 dB** (cut stays 12), the wide presets lowered ("Mic
   wanderer" 18 → 12, "Talking between songs" 15 → 9), the catalogue note, an Applications row.
2. **Lock-out of the relative window** (§2.4): measured, documented, bench row, gate row "Start". No automatic
   escape: both candidates cost more than the fault.
3. **Sung time counted** (§1.6): 60 %, so the clock times are about 1.5 × the nominal ones.
4. **The bleed rides with the voice** (§3.6).
5. **Voice chain with today's other new pedals** (§5.3): gate → suppressor → leveler → de-esser → dyn-eq → pitch
   correction → comp, and why the suppressor goes first.
6. **A key that contains the voice makes a loop** (§2.8).
7. **Host bypass in REAPER** (§2.7): the state is kept, not updated.
8. **A cheaper first remedy** for periodic bleed (§3.4): a voice range for YIN, before any spectral test.

### Decisions that override the body where they differ

- `boost` defaults to 6 dB. `time` is the ride's id. The ride's catch lasts 0.8 s, the loudness's 0.4 s. τ and
  τ_V never go under 50 ms.
- Learn writes `target`, never `output` (§5.2).
- Presets: no `target`, no `output`, eleven presets, the level rule of §6.
- The gate blocks the release and the Voice presets' detection values, not the coding (§3.4).

### The gate

Tightened (§3.4): three takes instead of two (the third is the bleed alone, so the bleed level is a number and
not a guess), false activity ≤ 1 % instead of 2 % (the prototype gives 0.5 %), a decision rule when the defaults
fail and the Loud rehearsal room preset passes, a floor on the sung time counted, a start test, a spread
criterion the prototype meets, and listening through the PA. The recordings are Raph's and stay out of the
repository; the prototype's present stems are copyrighted and stay where they are.

### Cross-cutting

- **gfx-dsp `loudness`**: new, no duplicate among the existing modules or the six other designs. It is the only
  new module of this pedal; the VAD stays in the crate.
- **Step clock, step patterns**: not concerned.
- **Hue**: none of its own (family slate `#4a5a6e` through `METAL_HUE.dynamics`, anodized by `CRATE_FINISH`).
  No collision with today's hues. The family already holds one anodized slate pedal (gfx-swell), told apart by
  its rune light and motif.
- **Voice-lane order across today's designs**: gfx-suppressor's own note says "after the gate, before de-esser
  and any compressor", gfx-dyneq's "after the de-esser, before the comp". This document places the leveler
  between them (§5.3). The suppressor's document does not mention the leveler: its coder should add "before
  gfx-leveler" to its `position_note`.
- **Ids**: `freeze` (bool gesture), `detect`, `hpf`, `amount`, `output`, `bypass`, `state` match their meaning
  elsewhere. New meters `ride` and `loud`.

### Recommendations for Raph

1. **Default `boost` 6 dB or 12 dB?** Recommended: **6**. It is the safe value with wedges, and the prototype
   loses 0.3 dB of p95 with it. 12 dB suits in-ears only; the "Mic wanderer" preset is there for it.
2. **Learn writes `target` (the lane keeps its level) or `output` (the lane goes to −18 LUFS)?** Recommended:
   **`target`**. Then inserting the block changes nothing until the singer moves.
3. **Name**: keep **"Leveler"**. It says what it does, golem's block type reads well (`leveler`), and "Rider"
   or "Ride" point at one product. "Steady" is a second choice if "Leveler" sounds too close to "leveling
   amplifier" (an optical compressor, which this is not).
4. **Freeze on the foot**: **momentary** by default (hold it for the scream or the off-mic line), latched as
   the option. A latched freeze forgotten on is a leveler that does nothing, with no sign of it but the meter.
5. **The takes** (§3.4): three, at a normal rehearsal, PA on. This is the only thing the release waits for.
6. **Ship before golem's Learn exists?** Recommended: yes, with the note that `target` is set by hand from the
   `loud` meter. Without it the detector starts for a lane within 20 dB of −18 LUFS, and a lane more than 6 dB
   under it keeps the boost on its limit.

### What remains open

- Periodic bleed louder than −15 dB re the voice: no setting here holds it. A gate before the block, or the
  remedies of §3.4 if Raph's room is that loud.
- The prototype is one song and one voice (a male rock voice, separated from a mix). Speech, rap, a low bass
  voice and a soprano have not been measured: "Talking between songs" and "Handheld rap mic" are designed, not
  measured. The bench's synthetic voice covers 110 and 220 Hz only; add 330 and 660 Hz at coding.
- `detect` Level on instruments was not prototyped at all: the three instrument presets rest on the law's
  arithmetic. Their check is the absolute mode of `preset-levels.py` and the listening renders.
- Whether the catch is heard as a "grab" (by ear), and the CPU (after code).
- golem-rack: the Learn action, the `ride` fader and `state` light on the block, `key_from` with a band sum, the
  foot mode of `freeze`, and whether REAPER's bypass should go through the parameter for this block.

## As coded (v0.1.0, 2026-12-25)

Coded by Claude Opus 5.5 from the body and the Review, with Raph's decisions of 2026-12-25: `boost` 6 dB and
`cut` 12 dB by default, the name "Leveler", `freeze` momentary on the foot by default, golem's Learn writes
`target` (never `output`), and the block ships before Learn exists (`target` set by hand from the `loud`
meter until then). **The gate (§3.4) blocks the release, not the code**: its rows are coded on file paths
and wait for Raph's three takes.

**Files.** `gfx-dsp/src/loudness.rs` (new: `KWeighting`, `Biquad64`, `MeanSquare`, `lufs`; §11);
`src/lib.rs` (the processor: detector, levels, VAD, ride, key, audio path), `src/plugin.rs` (VST3
"GoleM FX Leveler", class id `GoleMFxLevelr001`, 1 / 1 then 2 / 2 each with a 1- or 2-channel Key aux bus,
latency 0, read-only meters `ride`, `loud`, `state`), `src/sung.rs` (the bench's sung signal of §9, plus
synthetic drum and bass bleeds), `src/tests.rs` (§9's rows); `gfx-bench/src/leveler.rs` (the gate on
files, `gfx-bench leveler`); `presets/gfx-leveler.json` (the eleven presets of §6, as reviewed), face, groups
(Ride, Detection, Key, Output), `depends` (`voicing` on `detect` = Voice), gesture `freeze`, glyph `leveler`,
motif `rider`, `CRATE_FINISH` anodized, `ai.json` entry and rules, gfx-ui bundle and meters; gfx-bench
`EFFECTS` holds `gfx-leveler` and `gfx-leveler-level` (the same plugin in Level mode, so the common checks
run in both detection modes; left out of the manifest like gfx-pitch-poly).

### §9's rows, measured (`cargo test --release -p gfx-leveler --no-default-features -- --nocapture`)

On the sung signal of `src/sung.rs` (glottal pulses through /a/ /i/ /u/, 5 Hz vibrato, each phrase at the
same RMS, breaths in the gaps; a take's phrases carry syllables of −6 … +3 dB, so that its louder syllables
reach above the mean as a real voice's do), 48 kHz unless said. The generator itself at f0 110 / 220 / 330 /
660 Hz (the review asked for the last two): 97.7 – 98.1 % of the sung time counted, nothing in the pauses.

| Row | Measured | Pass |
|---|---|---|
| K-weighting | 48 kHz coefficients equal the standard's table within 10⁻⁶; every rate within 0.1 dB of the 48 kHz response 20 Hz – 20 kHz; 997 Hz at 0 dBFS −3.010 LUFS at 48 kHz, −3.037 at 192 kHz | yes |
| Loudness calibration | 997 Hz at −20 dBFS: `loud` −23.01 ± 0.05 with `hpf` 0 and 100 Hz, mono and 2 / 2 | yes |
| Steady state | input −30 / −18 / −6 LUFS, `boost` / `cut` 24: output −17.75 LUFS while singing in all three; `boost` / `cut` 6: the ride exactly +6.00 / −6.00 dB | yes |
| Amount | 10 dB under, `amount` 50 %: +5.0 dB | yes |
| Ride stage | `target` +6 / −6 dB, `catch` 0: 63 % in 0.721 s (τ 0.70) / 0.351 s (τ 0.35) | yes |
| Whole chain | −12 dB 1.64 / 2.70 s (table 1.59 / 2.65), −6 dB 1.36 / 2.37 (1.35 / 2.38), +6 dB 0.67 / 1.28 (0.66 / 1.28), +12 dB 0.58 / 1.16 (0.57 / 1.16) | yes, within 3.5 % |
| Phrase catch | after 2 s: 90 % in 0.81 s (−12 dB, mark 0.83) and 0.35 s (+12 dB, mark 0.39); `catch` 0: 2.72 / 1.21 s | yes |
| Lock-out | from reset, 20 dB under the target: counted at 1.92 s, in the first phrase (0.5 – 4.2 s); 25 dB under: not counted in 60 s (the documented limit; the synthetic voice's syllables span 9 dB) | yes / reported |
| Hold in pauses | breaths and pink noise at −45 LUFS: `state` 0 for 100 % of pause time, the ride still (0.00 dB); synthetic drum loop 22 dB under: `state` 0 for 73.8 %, the ride within 0.24 dB in every pause | breaths, pink: yes; synthetic drums: the ride yes, `state` **no** (below) |
| Periodic bleed | synthetic bass line (E1 – G2) 22 dB under, defaults: 96.3 %; 15 dB under, Loud rehearsal room: 97.1 % | yes |
| Return | the ride holds 4 s, then falls 2.0 dB / s to exactly 0 | yes |
| Freeze | during a −12 dB step: the ride within 0.01 dB; released, it resumes and rides | yes |
| Transparency | `amount` 0, `output` 0: bit-identical; silence in, silence out | yes |
| Gain sidebands | 100 Hz glottal voice (the low voice), a 12 dB cut in the catch: −78.6 dBc at the defaults (mark −75), −65.8 dBc at the fastest settings (mark −65). A 40-harmonic pulse, which no voice produces, gives −75.5 / −62.9 (reported) | yes |
| Rates | 44.1 – 192 kHz: ride trajectories within 0.038 dB | yes |
| Music follow | key = pink noise +6 LU, `music` 100 %, `above` +3: target_eff = M + 3 within 0.3 LU, 63 % (in power) in 1.49 s; no key: inert | yes |
| Stereo | L = R: the same ride as mono (< 10⁻⁴ dB), L = R out; L ≠ R: one gain | yes |
| Bypass | bypassed: the input exactly, while the ride moves; engaged: the full gain after 10 ms, no jump | yes |
| Determinism | two renders equal; blocks of 37, 512 and 4,096 equal | yes |
| CPU (`cpu`, ignored test, flush-to-zero as in a host) | Voice 0.062 µs / sample mean, worst block of 32 0.72 µs / sample; Level 0.031 / 0.52. gfx-bench check: 55 ns (Voice), 28 ns (Level) mono | yes (≤ 0.4 / 0.1) |
| Presets | absolute mode of `tools/preset-levels.py`: last Δ +0.0 … +0.9 dB (below); none sets `target`, `output` or `freeze` | yes |

`gfx-bench check gfx-leveler` and `gfx-bench check gfx-leveler-level`: 32 / 32 each at 44.1 / 48 / 96 /
192 kHz, no exemption (latency 0 measured = reported; click bound −50 dB). The VST3 is proven by
`cargo build -p gfx-leveler --release --features gui` (GetPluginFactory exported); `cargo xtask bundle` is
not run from a nested worktree.

**The synthetic drum row that misses.** It is the hard problem of §2.4 (periodic bleed within the window),
made harsher than a kit by the test signal: the synthetic snare holds a 190 Hz shell tone as loud as its
wires for 80 ms and its kick sweeps 150 → 50 Hz (YIN clarity 0.9), so `state` reads them as voice for a
quarter of the pause time, while the ride moves less than 0.5 dB in each pause. Kept as a regression bound
(≥ 70 %), not as a pass; §9's mark is checked instead on golem's real drum DIs, through the gate tool (next).
The [I] of §2.4 ("drum and cymbal bleed … are aperiodic") holds for cymbals and snare wires, not for every
kick and tom: see the funk kit below.

### The gate on files (`gfx-bench leveler`, README §3.4)

```sh
gfx-bench leveler take1.wav take2.wav take3.wav --pauses take1.pauses     # Raph's takes
gfx-bench leveler --synthetic <dir> [--bleed a.wav]… [--bleed-db -22] [--f0 110]
```

Takes: mono (a stereo file's first channel), PCM or float WAV, any rate; `take1.pauses` holds take 1's
pauses marked by hand, one `start end` in seconds per line, `#` comments. Each take runs at the defaults
and with the Loud rehearsal room preset, and the tool prints §3.4's rows and the decision rule's verdict.
Coded choices, stated: the pause rows start **200 ms into each marked pause** (the 150 ms hangover, in which
the ride finishes its step by design, and YIN's 29 ms window belong to the phrase; the prototype's pauses
started later still, its voice truth falling 45 dB through a 50 ms smoother); the bleed level is take 3's
BS.1770 integrated loudness against take 1's over its sung part; the spread row compares 3 s loudness
spreads of take 2 in and out and take 1 out, over the windows within 20 dB of the loudest; the Loud
rehearsal room preset's sung-time mark is 40 % (the design accepts its 42 %). Without `--pauses` the
pause rows read take 3, played after take 1, as all pause.

`--synthetic` writes take1 / take2 / take3 and the pauses file (180 s of the sung signal at −22 LUFS, f0
110 Hz; take 2 walked ±8 dB with five −12 dB head turns, as `proto/test2.py`; take 3 the bleed alone, 40 s)
and runs the same code. With golem's DIs as bleed (converted to WAV, looped):

| Bleed (golem DIs; level as measured) | Defaults: false activity / rise per min / counted / levelling | Loud rehearsal room: false / rise | Verdict |
|---|---|---|---|
| rock drums + finger bass, −21.0 dB | 0.33 % / 0.79 dB / 97.6 % / 4.54 → 3.10 dB (0.68 ×) | 0.01 % / 0.15 dB | pass at the defaults |
| metal drums + sustain bass, −19.9 dB, f0 220 Hz | 0.00 % / 0.03 dB / 98.0 % / 0.68 × | 0.00 % / 0.00 dB | pass at the defaults |
| finger bass alone, −20.0 dB | 0.01 % / 0.09 dB / 97.6 % / 0.68 × | 0.00 % / 0.00 dB | pass at the defaults |
| rock drums + pick bass, −17.8 dB | **2.87 %** / **2.19 dB** | 0.20 % / 0.49 dB | the preset's values would become the default's |
| rock drums + pick bass, −14.9 dB | **6.24 %** / **4.54 dB** | 0.42 % / **1.11 dB** | fail: §3.4's remedies |
| funk drums alone, −19.1 dB | **2.23 %** / **4.64 dB** | 1.00 % / **3.81 dB** | fail: §3.4's remedies |
| synthetic drums + bass, −22.1 dB | **1.25 %** / **1.54 dB** | 0.00 % / 0.00 dB | the preset's |

This is the review's picture: the defaults hold to about −20 dB of band bleed, the preset to about
−17 dB, and the start row passes everywhere (the first phrase counted 0.06 – 0.07 s in). Two cautions: the
synthetic voice is voiced throughout, so it counts 94 – 98 % of the sung time where a real voice counted 60 %
(the counted row and the levelling row are optimistic until Raph's takes); and the funk kit alone, whose
toms and kick ring as pitched notes, is the worst bleed found, which a gate before the leveler or the
first remedy (a voice range for YIN) would have to answer. Read without its pauses file, the rock drums +
finger bass case gives 1.68 % of false activity on take 3 (40 s of bleed alone after the song) against
0.33 % in the song's own pauses: a long instrumental stretch lets the ride drift toward the bleed more
than short gaps do; the Loud rehearsal room preset holds it to 0.16 %.

**Pending Raph's takes** (§3.4): the bleed level of his room, the gate's rows on take 1 – 3, the listening
row through the PA and on headphones, and with them the Voice presets' detection values (`window`,
`voicing`, `floor`) and the release.

### Presets (§6)

The eleven presets as reviewed, unchanged: no preset sets `target` or `output` (build-descriptors.py now
refuses one that does, for every pedal listed in its `ABSOLUTE_LEVEL`), `freeze` off, `music` 0.
`tools/preset-levels.py` has the absolute mode (`--absolute`, the default for gfx-leveler; `--inst` keeps
one instrument's presets; DIs that are not WAV go through ffmpeg). Last pass's Δ (the four passes'
Δ in the script's output):

| Presets | DIs | Last Δ |
|---|---|---|
| the eight Voice presets | synthetic takes 1 and 2 with golem's rock drums + finger bass at −21 dB (no voice DI yet) | +0.0 … +0.2 dB |
| Acoustic guitar rider | golem's `clean`, `funk` | +0.1 / +0.2 |
| Keys patch leveler | golem's `clean`, `funk` (keys exist as MIDI only: a guitar stand-in, to redo on a rendered patch) | +0.1 / +0.5 |
| Bass section rider | golem's bass `finger`, `pick`, `sustain` | +0.5 / +0.8 / +0.9 |

`level_db` 0 is therefore true in §6's sense. The Voice rows are to be run again on Raph's take 1.

### Dormant bypass (2027-01-01)

Asked by golem-rack after gfx-fuzz ran its circuit bypassed (gfx-bench before, 48 kHz: transparent,
33 ns / frame bypassed against 33 playing). **Exempted: the analysis runs on while bypassed**, by design
(§2.7): the detector, VAD and ride keep levelling so the gain is right the moment the pedal is engaged,
and golem's learn reads `loud`; the learned V and g are never lost on a bypass. gfx-bench `bypass_runs`
says so. What is done:
- Once the 10 ms fade reaches the input, the audio path is idle: the output is the input bit for bit
  10.0 ms after the switch (`tests::dormant`, blocks 32 – 128, L = R and L ≠ R, `target` and `output`
  moved while bypassed). Bypassed 14 – 18 ns / frame against 16 – 17 on (Level, test); gfx-bench Voice
  32 vs 49 ns, Level 15 vs 18 ns. The analysis is the pedal's whole cost (K-weighting, `hpf`, YIN in
  Voice); the multiply it saves is nothing.
- Switched on: the gain the ride holds applies through the 10 ms fade. Held note (110 + 220 Hz,
  −11 dBFS; target −16 LUFS, Level, +2 dB output): within 1 dB after 4 ms; step 0.0095 (steady 0.0095);
  below 20 Hz 0.0012 against 0.0010 for the switch to bypass.
- Arrival: while only silence (peak < −50 dBFS, main and key) came in since reset, the bypass switches
  at once and what a patch sets lands at once: `output` without its glide, V on the new `target` (what
  reset gives; nothing was learned yet). The render is bit for bit the pedal's loaded with it. Golem's
  arrival (−90 … −60 dBFS floor or DC, the scene, a note): bypassed, the audio path idle within the
  first block; on, worst block ≤ 8 µs (steady ≤ 2 µs).
- Goldens: every §9 row unchanged (`bypass_keeps_riding_and_crossfades` included).

### Deviations from the design, and why

- **Voiced test: the chosen lag's refined frequency** (`candidates()[0]`, in the open interval
  70 – 1,000 Hz) instead of `period_hz()`. `period_hz()` keeps its last interior value when an analysis
  lands on the edge of the lag range, so a fresh clarity could pair with a stale frequency; the candidate
  reads at or under 70 Hz there and is refused, which is the edge rejection §2.4 asked for.
- **The ride's catch floor** is min(τ, max(τ / k, 50 ms)): the catch never slows a time constant that
  `time` / `cut_rate` already put under 50 ms (`time` 100 ms at `cut_rate` 400 % is 25 ms outside the catch).
- **Freeze** also holds the inactivity and catch counters and the Return glide (the design said g and V);
  `state` shows the detector while frozen, without the hangover.
- **The key's M** starts at the key's fast level the first time it crosses −60 LUFS, so the 3 s before
  music follow acts are a real short-term reading rather than a rise from silence.
- **YIN's silence floor** is `floor` − 10 dB read as dBFS on its decimated window (YIN's own measure), not
  LUFS.
- **Two bench signals added for honesty**: the gain-sideband row uses a glottal voice at 100 Hz (the row's
  "low voice") and reports the 40-harmonic pulse beside it; the hold and bleed rows report their synthetic
  drum and bass results as regression bounds and check §9's marks on golem's DIs through the gate tool.
- **The §4 tables' last column is "Role"** (was "Help"), the column build-descriptors.py reads for help.
- **ai.json**: `gfx-suppressor` is not in `pairs_well_with` yet (the crate is not on main; the build
  refuses an unknown id): to add when it lands, with the suppressor's "before gfx-leveler". The rule
  `voice-lane-order` now names gfx-leveler after the gate; `leveler-before-comp` and `leveler-not-a-comp`
  are added.

### What golem-rack must do

1. **Catalogue entry** of §5.1 as written (`type` `leveler`, plugin "VST3: GoleM FX Leveler (GoleM)", face
   `target` −40 … −6 LUFS default −18, `time` 100 – 5,000 ms default 700, `boost` 0 – 24 dB default 6, `cut`
   0 – 24 dB default 12, `detect` Voice · Level, `freeze` bool), category `dynamics`, roles voice / guitar /
   bass / keys, `role_blocks` for voice; class id `GoleMFxLevelr001`; **after the gate passes**.
2. Engine table row **without `key: true`** until `key_from` routes a band sum (§2.8); `output` is the
   EXP-capable parameter (descriptor `exp: true`).
3. Meters: `ride` (−24 … +24 dB) as a moving fader on the block, `state` as the Ride / Idle light, `loud`
   (−70 … 0 LUFS) on the sheet for setting `target` by hand.
4. **Learn target** (§5.2): read `loud` over 5 s of `state` = 1 and write `target`; never `output`.
5. Foot mode for `freeze`: **momentary** by default, latched as the option (gesture: never stored on).
6. Later: `key_from` with the sum of the other lanes, for music follow; whether REAPER's bypass should go
   through the parameter for this block (the detector keeps running while Ardour bypasses by parameter).
