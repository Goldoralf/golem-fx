# gfx-delay

> **Status: CODED** (v0.1.0, 2026-11-12) — Digital / Tape / BBD / Lo-Fi; glide or two-head crossfade on time changes; taps, reverse, loop pitch (correlation-spliced grain shifter, ±3 cents) and frequency shift (IIR Hilbert pair), low / high cut, sweep, diffusion, age, bounded saturation (110 % self-oscillates and recovers); ducking, swell, hold, mono / stereo / ping-pong / dual, width, kill dry, trails; repeats land on the sample (the loop colour's group delay is compensated in the read heads); 7 behaviour tests, bench green. Choices made in code: the trails switch is the VST3 bypass parameter with id `bypass` (1 = off), not `on`; `direction` Reverse plays the main head only (taps are ignored while reversed).

golem's delay. Stands for golem's `delay` block (today ReaDelay, tempo-synced), keeping its parameter ids
and units ([golem contract](../docs/golem-contract.md)). The aim is the best live delay: three canonical
engines (digital, tape, bucket-brigade), a colourful but safe feedback loop, ducking so the repeats never
clutter the playing, and real trails.

## 1. State of the art

Survey of 2026-11-12. **[V]** read in the source; **[I]** inference or not re-checked (several vendor
sites refused automated reading).

### Commercial references

| Product | What it does best | What we take |
|---|---|---|
| [Soundtoys EchoBoy](https://www.soundtoys.com/product/echoboy/) [V] | 30 styles (EchoPlex, Space Echo, Memory Man, DM-2…), each a bundle of loop colour, modulation and saturation; Single / Dual / Ping-Pong / Rhythm | An engine = a bundle of loop colour + modulation + saturation |
| [TC 2290](https://www.soundonsound.com/reviews/tc-electronic-2290-p) [V] | "Dynamic delay": the repeats duck under the playing and bloom between phrases | **Ducking**, the biggest live win |
| [Strymon El Capistan](https://strymon.net/elcapistan) [V] / [Timeline](https://www.strymon.net/product/timeline/) [I] | Low End Contour (high-pass on the repeats), tape wear that scales with speed; dTape, dBucket; spillover | Low-cut in the loop; trails |
| [Valhalla Delay](https://valhalladsp.com/shop/delay/valhalla-delay/) [I] | Tape / BBD / Digital / Ghost / Pitch modes driven by a few macros (Era, Age) | Few macros over engine internals |
| [FabFilter Timeless 3](https://www.fabfilter.com/products/timeless-3-tape-delay-plugin) [I] | Filters in the loop, tape-style pitch glide on time change | Glide or crossfade, user's choice |
| [Line 6 DL4 MkII / Helix](https://line6.com/dl4-mkii/) [I] | Vintage Digital, Transistor Tape, Elephant Man (BBD), Ducked Delay | The three canonical engines |
| [Fractal Axe-Fx](https://www.fractalaudio.com/downloads/manuals/fas-guides/Fractal-Audio-Blocks-Guide.pdf) [I] | Mono / Stereo / Ping-Pong / Dual, ducker, drive and filters in the loop, spillover ([VP4](https://www.manualslib.com/manual/3588892/Fractal-Vp4.html?page=32) [V]) | Stereo modes, ducker |
| [Boss RE-202](https://www.boss.info/global/products/re-202/) / Echoplex EP-3 [I] | Space Echo saturation and wow; the Echoplex preamp is loved on its own | Drive before the tape |

### Open source

| Project (licence) | Idea |
|---|---|
| [Airwindows](https://github.com/airwindows/airwindows) (MIT) | TapeDelay2 (already golem's `delay-tape-aw`), PurestEcho, ToTape: cheap, characterful saturation and flutter |
| [CHOW Tape](https://github.com/jatinchowdhury18/AnalogTapeModel) (GPL-3) | Hysteresis, loss filters, wow / flutter |
| [jpcima/bbd-delay-experimental](https://github.com/jpcima/bbd-delay-experimental) (BSL-1.0) | Raffel & Smith BBD delay |
| [Surge XT](https://github.com/surge-synthesizer/surge) (GPL-3), [Vital](https://github.com/mtytel/vital) (GPL-3) | Crossfeed, filters in the loop, ping-pong variants |
| [LSP](https://github.com/lsp-plugins/lsp-plugins) (LGPL-3) | Clean, real-time-safe structure |

### Papers

- Arnardottir, Abel & Smith, *A Digital Model of the Echoplex Tape Delay*, AES 125 (2008)
  ([AES](https://www.aes.org/e-lib/browse.cfm?elib=14800)) [V]: wow and flutter as a few quasi-periodic
  components (capstan, pinch wheel) plus drift; anti-aliasing that follows the head. Deterministic by
  construction (fixed phases, seeded noise).
- Chowdhury, *Real-time Physical Modelling for Analog Tape Machines*, DAFx 2019 [V]: full hysteresis; too
  costly inside a feedback loop — a light saturator is enough here.
- Holters & Parker (DAFx 2018), Raffel & Smith (DAFx 2010): BBD, shared with gfx-chorus.
- Laakso, Välimäki et al., *Splitting the Unit Delay*, 1996: Lagrange / Hermite for a moving read head,
  never an allpass.

### What we conclude

1. Three engines cover the canon: **Digital, Tape, BBD**.
2. **Time changes** are either a **glide** (the read head slews: tape pitch bend) or a **crossfade** (two
   heads, no pitch artefact). Both are needed.
3. **The loop** carries the colour: low-cut, high-cut, soft saturation (bounded, so high feedback stays
   safe), modulation, DC blocker.
4. **Ducking** (TC 2290) and **trails** are what make a delay live-grade.
5. **Full coverage is the goal** (the Timeline has 12 machines; EchoBoy 30 styles): the design covers
   digital, tape, BBD, lo-fi, reverse, multi-head / pattern taps, pitch and frequency-shifted repeats,
   swell, ducking, filter sweep, diffusion, hold. Each is a block in the loop, so they **combine** (a
   reversed, diffused tape delay with octave-up repeats is three switches).
6. Skipped: a free tap editor (patterns cover the uses; a golem UI question), groove / feel, tap tempo
   (the host gives the tempo), full tape hysteresis, a looper (golem has one).

## 2. Design

### Signal path

```
in ─┬──────────────────────────────────────────────────────────────── dry (× kill_dry) ──┐
    └▶ ×on ▶ swell ▶ drive ▶ (+) ▶ write ▶ read (taps, forward / reverse, mod, glide / crossfade)
                              ▲      ▶ loop pitch / freq shift ▶ low-cut ▶ high-cut (sweep) ▶ diffusion
                              │                                                 ▶ sat (age) ▶ DC ─┐
                      └────────────── × feedback (+ crossfeed in ping-pong) ◀───────────────┤
                                                                     wet × mix × duck ◀──────┴▶ out
```

### Engines

| `model` | Loop colour | Modulation | Time change (glide Auto) |
|---|---|---|---|
| **Digital** (default) | flat, slight top roll-off (SDE-3000 era) | very light | crossfade |
| **Tape** | head bump, high-frequency loss growing with each pass, tape saturation | wow + flutter (Echoplex model) | glide (pitch bend) |
| **BBD** | darker as the time grows (filters track the clock), compander softness, optional hiss | light, triangle | glide |
| **Lo-Fi** | early digital: sample-rate and bit-depth reduction **inside the loop** (each repeat grainier), no anti-alias smoothing (DL4 "Lo Res", Timeline "Lo-Fi") | none | crossfade |

### Trails

Golem's on / off for this block goes through a parameter, not the host's bypass, so the repeats ring out:

- `on` is exported as nih-plug's bypass parameter (`make_bypass`, VST3 `kIsBypass`, inverted). **Ardour**
  then keeps the plugin running and drives that parameter instead of deactivating it [V, Ardour
  `PluginInsert::enable`]. **REAPER** stops processing a host-bypassed plugin, so golem switches gfx-delay
  by that parameter, as it already does for GoleM Freeze (`switch_param_of` in `golem_rig.lua`) —
  golem-side change, to agree.
- `on` → off: the input into the line fades out in 5 ms; the dry stays; with `trails` on the repeats
  decay naturally, with `trails` off they fade in 20 ms, then the pedal is dormant.
- off → on: click-free.
- **Dormant bypass** (after 0.8.6, golem-rack's request; gfx-fuzz the reference). Once bypassed and
  settled nothing runs and the buffers are left as they are: the output is the input bit for bit,
  0.1 – 0.5 ns per frame instead of 140 – 270. Trails off: at the 20 ms fade's end (`kill_dry`'s
  return is now a 10 ms linear ramp; until 0.8.6 a 5 ms one-pole took 69 ms to snap). Trails on: once
  the loops' output has stayed under −120 dBFS (`TAIL_GONE`, under any converter's floor) for twice
  the longest head (reverse reads that far) + 10 ms; factory cascade (35 %): 5.0 s after the switch,
  Tape at 60 %: 7.7 s; held or self-oscillating (110 %) it never rings out, never dormant. On the way
  to bypass the knobs freeze and a structural change does not dip the trail: they land on the wake.
  Switched on: from rest on the current settings, the lines not cleared (they read as silence until
  written again: no 8 s memset on the audio thread; 0.8.3's clear once per bypass is gone), the input
  fading in (5 ms), the first repeat a head later, as from a fresh start. Held note: no step over the
  steady one; sub-20 Hz thump at most the switch to bypass's (`kill_dry`: 0.0012 vs 0.0013). While
  only silence (peak < −50 dBFS) has come in since reset, the knobs, the structure and the bypass land
  at once (no dip, no head glide), and a trail of silence is no trail. `tests`: `bypassed_*`,
  `trails_then_dormant`, `unbypass_and_bypass_on_a_held_note`, `arrival_in_a_chain` (`dormant_kit.rs`).

## 3. Parameters

Catalogue ids kept; `time` keeps the catalogue's option order (options are appended at the end).

| id | Name | Type | Range | Catalogue | Default | Smooth | EXP | Role |
|---|---|---|---|---|---|---|---|---|
| `time` | Time | e | 1/4• · 1/4 · 1/8• · 1/8 · 1/8T · 1/16 · 1/2 · 1/4T · 1/16• · Free | first 6 | 1/8• | glide | | Note value at the host tempo (fallback 120 BPM); Free = `time_ms` |
| `feedback` | Feedback | f | 0 – 110 % | 0 – 75 | 35 % | 30 ms | ✓ | Linear loop gain (golem's `pct_db` law: 35 % = × 0.35). Above 100 % the loop self-oscillates, bounded by the saturator: the tape-echo performance trick on an EXP pedal |
| `mix` | Mix | f | 0 – 100 % | 0 – 50 | 25 % | 20 ms | ✓ | **Wet level, dry at unity**: linear wet gain = mix / 100 (golem's `pct_db` law, kept) |
| `model` | Model | e | Digital · Tape · BBD · Lo-Fi | new | Digital | crossfade | | §2 |
| `time_ms` | Time (free) | f | 1 – 4,000 ms | new | 375 ms | glide | ✓ | Used when `time` = Free. From comb / doubling (1 – 40 ms) to long ambient repeats |
| `glide` | Time Change | e | Auto · Glide · Crossfade | new | Auto | — | | Auto = the engine's own (table §2) |
| `glide_ms` | Glide Time | f | 10 – 1,000 ms | new | 150 ms | — | | Slew or crossfade duration |
| `low_cut` | Low Cut | f | 20 – 1,000 Hz | new | 80 Hz | 30 ms | | In the loop: each repeat thinner |
| `high_cut` | High Cut | f | 1 – 20 kHz | new | 20 kHz (off) | 30 ms | ✓ | In the loop, on top of the model's own roll-off: each repeat darker |
| `drive` | Drive | f | 0 – 100 % | new | 0 % | 30 ms | | Extra saturation into the loop, on top of the model's own (Echoplex preamp idea) |
| `mod` | Modulation | f | 0 – 100 % | new | 50 % | 50 ms | | 50 % = the model's own wow / flutter / chorus; 0 = none; 100 = exaggerated. Deterministic |
| `diffusion` | Diffusion | f | 0 – 100 % | new | 0 % | 30 ms | | Allpass smear in the loop: repeats blur into a wash (ambient, EchoBoy / Valhalla) |
| `taps` | Taps | e | Single · Heads 1+2 · Heads 1+2+3 · Heads 1+3 · Golden · Triplet Gallop · Dotted + Quarter · Swing | new | Single | crossfade | | Extra playback taps before the feedback point. Heads = Space Echo (⅓, ⅔, 1); Golden = taps at 0.382 and 0.618 (dense, non-rhythmic); Dotted + Quarter = The Edge's two delays in one |
| `direction` | Direction | e | Forward · Reverse | new | Forward | crossfade | | Reverse: each repeat plays backwards, in windows of one delay time, crossfaded at the seams |
| `loop_pitch` | Loop Pitch | f | −12 – +12 st | new | 0 (off) | 50 ms | | A pitch shifter in the loop: each repeat climbs or falls (crystal delays at +12, shimmer delay at +7 / +12, detuned repeats at ±0.1) |
| `loop_shift` | Loop Freq Shift | f | 0 – 100 % (50 = off) | new | 50 % | 50 ms | | A frequency shifter in the loop (±50 Hz, log): repeats drift inharmonically (Valhalla "Ghost"); small values = barber-pole phasing echoes |
| `age` | Age | f | 0 – 100 % | new | 0 % | 50 ms | | Wear of the medium, per model: Tape = more wow, dropouts, crinkle, treble loss; BBD = more clock noise and compander pumping; Lo-Fi = lower rate and bits; Digital = none |
| `swell` | Swell | f | 0 (off) – 2,000 ms | new | 0 | — | | Auto volume swell into the delay: pick attacks removed from the repeats (pad delays) |
| `sweep` | Loop Filter Sweep | f | 0 – 100 % | new | 0 % | 30 ms | | A slow LFO on the loop's band-pass: each repeat filtered differently (Timeline "Filter") |
| `duck` | Ducking | f | 0 – 24 dB | new | 0 dB | 30 ms | ✓ | Wet attenuation while playing |
| `duck_thresh` | Duck Threshold | f | −60 – 0 dB | new | −30 dB | 20 ms | | |
| `duck_release` | Duck Release | f | 50 – 2,000 ms | new | 300 ms | — | | How fast the repeats bloom back |
| `stereo` | Stereo | e | Mono · Stereo · Ping-Pong · Dual | new | Mono | crossfade | | Dual: right time = left × `ratio` |
| `ratio` | Dual Ratio | f | 0.5 – 2 × | new | 1.5 × | glide | | |
| `width` | Width | f | 0 – 100 % | new | 100 % | 30 ms | | Wet only |
| `kill_dry` | Kill Dry | b | off / on | new | off | 5 ms | | For parallel routing. Ignored in bypass: a bypassed effect is its input |
| `hold` | Hold | b | off / on | new | off | 20 ms | ✓ | Freeze: input muted, loop gain 1, saturation bypassed |
| `on` | On | b | off / on | new | on | §2 | | Bypass parameter with trails |
| `trails` | Trails | b | off / on | new | on | — | | |

Models own their voicing (Tape's head bump and loss, BBD's clock-tracking darkness); `high_cut`, `drive`
and `mod` act on top of it, as the contract's parameter conventions require.

Layouts: stereo 2 / 2 by default (ping-pong, dual, width), mono 1 / 1 offered; with `stereo` = Mono the two
outputs are identical.

Real-time: the line is allocated in `initialize` for 8 s at the highest sample rate, stereo (reverse and
multi-tap read behind the main tap). The loop pitch shifter is gfx-dsp's delay-line shifter (as in
gfx-shimmer: inside a loop its delay is part of the repeat, no reported latency); the frequency shifter is
an IIR Hilbert pair (zero latency). Modulation restarts at phase 0 and a fixed seed on reset.

## 4. Applications

| Use | Settings to start from | Feature that matters |
|---|---|---|
| Dotted-eighth rhythm (U2) | Digital, `time` 1/8•, feedback 35 %, mix 30 %, `stereo` Ping-Pong | Sample-accurate sync to the host |
| Slapback (rockabilly, country) | Tape, `time` Free, `time_ms` 110, feedback 10 %, mix 30 % | Tape colour on a single repeat |
| Lead, repeats out of the way | Digital, `time` 1/4, feedback 30 %, mix 30 %, `duck` 9 dB | Ducking: the solo stays clear, the repeats fill the gaps |
| Ambient wash | BBD or Tape, `time` 1/4, feedback 60 %, mix 35 %, `diffusion` 60 %, `high_cut` 4 kHz, `low_cut` 200 Hz | Diffusion + loop filters |
| Thickening | Digital, `time` 1/16, feedback 10 %, mix 20 % (golem's preset) | |
| Dub, self-oscillation on the pedal | Tape, feedback 60 %, EXP on `feedback` up to 110 %, `drive` 40 % | Bounded self-oscillation; EXP also on `time_ms` with `glide` Glide for pitch dives |
| Space Echo rhythms | Tape, `heads` 1+2+3, `time` 1/4•, feedback 35 % | Multi-head |
| Wide stereo from a mono guitar | `stereo` Dual, `ratio` 1.5, `width` 100 % | |
| Parallel lane (wet only) | `kill_dry` on, mix 100 % | |
| Scene change with the tail ringing | `on` off with `trails` on | Trails through the bypass parameter |
| Freeze a chord under a solo | `hold` on a footswitch | Hold |
| Reverse solo (Hendrix "Are You Experienced") | `direction` Reverse, `time` 1/2, feedback 0 %, mix 100 %, `kill_dry` on | Reverse windows crossfaded |
| Reverse ambience behind chords | Reverse, feedback 40 %, `diffusion` 50 %, mix 35 % | |
| Crystal / octave-up repeats | Digital, `loop_pitch` +12, feedback 55 %, `high_cut` 6 kHz | Shifter in the loop |
| **Shimmer delay** (Timeline "Ice") | BBD or Digital, `loop_pitch` +12, `diffusion` 60 %, feedback 60 %, `high_cut` 5 kHz, `swell` 200 ms | Shifter + diffusion in the loop: the repeats blur into a rising pad |
| Falling, haunted repeats | Tape, `loop_pitch` −0.3, feedback 60 %, `age` 60 % | |
| Ghost echoes | `loop_shift` 60 %, feedback 65 %, `diffusion` 40 % | Frequency shifter in the loop |
| The Edge, two delays at once | `taps` Dotted + Quarter, `time` 1/4, feedback 30 % | |
| Dense non-rhythmic thickening | `taps` Golden, `time_ms` 180, feedback 20 %, `diffusion` 30 % | |
| Worn-out tape echo | Tape, `age` 80 %, `mod` 70 %, `drive` 40 % | Age |
| 8-bit / lo-fi repeats | Lo-Fi, `age` 60 %, feedback 45 % | Degradation accumulates per repeat |
| Pad delay (no attacks) | `swell` 300 ms, `time` 1/4•, feedback 55 %, `diffusion` 60 %, mix 50 % | Swell |
| Moving filtered repeats | `sweep` 60 %, feedback 60 % | |
| Doubling / ADT | `time_ms` 25, feedback 0 %, `mod` 60 %, mix 80 % | Short time range |
| Tuned comb / resonator | `time_ms` 5, feedback 95 %, EXP on `time_ms` | 1 ms minimum, glide |

## 5. Bench suite (on top of gfx-bench's common checks)

| Check | Pass |
|---|---|
| Sync | at 120 BPM, each `time` value lands on its sample (± 1) |
| Tempo change | host tempo 120 → 90 mid-repeat: glide or crossfade per setting, no click |
| Feedback 110 % | self-oscillation settles at a bounded level (≤ −6 dBFS in the loop), no NaN, recovers when feedback drops |
| Loop filters | the n-th repeat's spectrum matches n passes of low-cut / high-cut |
| Ducking | wet −`duck` dB while playing, back within `duck_release` |
| Trails | `on` off: repeats continue (trails) or fade in 20 ms (no trails); no click either way |
| Hold | the loop sustains without growing or decaying beyond ± 0.5 dB over 30 s |
| Reverse | each window is the exact time-reversal of the input segment; seams click-free; window = delay time ± 1 sample |
| Loop pitch | n-th repeat shifted by n × `loop_pitch` ± 3 cents; bounded at feedback 100 % |
| Taps | each pattern's taps at their ratios ± 1 sample |
| Lo-Fi / Age | degradation accumulates per repeat; deterministic (same render twice) |
| Mono / stereo | Mono mode: L = R |
| Presets | golem's 10 delay presets (Standard, Slapback, Dotted eighths, Ambient…) on clean and lead-clean |

Listening against ReaDelay (golem renders) and between engines, blind, level-matched.
