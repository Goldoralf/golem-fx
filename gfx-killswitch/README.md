# gfx-killswitch

> **Status: CODED** (v0.1.0, 2026-11-12) — raised-cosine edges clamped to 45 % of the segment (they always reach their target), fast opening ending on the step boundary, 16-step patterns with accents, swing and offset, host-position sync, zero-latency pick restart (high-passed fast / slow envelopes, the JSFX's `sens` mapping), Gate / Sine / Triangle / Ramp shapes, momentary kill, restart, autopan width, engage through the VST3 bypass parameter, read-only `steps_count` / `picks_count`; 5 behaviour tests, bench green. Choices made in code: pattern, steps, accents, shape and swing take effect at the next step boundary (a change mid-step would cut or open the step at once); a final slew guard over min(`smooth`, 1 ms) catches a change that lands exactly on a boundary; the bar anchor is beat 0 (4 / 4 assumed: the transport gives no bar start).

golem's rhythmic kill switch / stutter / slicer. Stands for golem's `killswitch` block (today golem's own
`golem_killswitch.jsfx`), keeping its parameter ids and units ([golem contract](../docs/golem-contract.md)).
The aim: the Buckethead / Tom Morello kill switch, a tight trance gate locked to the song, and a tremolo,
in one zero-latency block that never clicks unless asked to.

## 1. What the JSFX does today

From `~/golem/reaper/Effects/golem_killswitch.jsfx`:

- A phase per step, open for `length`, then cut by `depth`; the gain follows a linear, slew-limited ramp
  of `smooth` ms.
- Triggers: **Engage** (inferred from a gap of more than 150 ms in `time_precise()`), **Pick** (peak hold
  35 ms, release 30 ms, compared with an 80 ms average; `sens` sets a rise of 12 … 2 dB and a floor of
  −30 … −60 dBFS; 50 ms refractory), **Beat** (phase from `beat_position`, once per block).
- Traps it respects: no negative minimum, append-only parameters, witness counters.

Its defect: the ramp is slew-limited, so when `smooth` is longer than a segment the gain never reaches its
target. At 1/32 and 200 BPM a step is 9.4 ms: with `smooth` 20 ms the "kill switch" becomes a shallow
wobble.

## 2. State of the art

Survey of 2026-11-12. **[V]** read in the source; **[I]** inference.

| Reference | What it does best | What we take |
|---|---|---|
| Hardware kill switch [I] | A hard cut, the "clack" | `smooth` 0 = a true hard cut, always available |
| [Boss SL-2 Slicer](https://in.boss.info/products/sl-2/) [V] | 8 pattern types × 11 variations, stereo ping-pong | Step patterns |
| [Soundtoys Tremolator](https://www.soundtoys.com/wp-content/uploads/Tremolator-Manual.pdf) [V] | Groove (swing / shuffle), Accent, custom rhythms where each event triggers one cycle, editable shapes | Swing, accents, offset |
| [Cableguys ShaperBox / VolumeShaper](https://www.cableguys.com/support/audio-automation-midi-and-timing) [V] | **Audio trigger** restarts the pattern on each transient; anti-click smoothing | Pick restart, clean edges |
| [Strymon Flint](https://www.strymon.net/amplifier-tremolo-technology-white-paper/) [V] | Tremolo shapes from real circuits (harmonic, power tube, photocell) | Shapes beyond the gate |
| [Bello et al., *A Tutorial on Onset Detection in Music Signals*, 2005](https://www.cs.bu.edu/fac/snyder/cs583/Literature%20and%20Resources/bello_onset_tutorial.pdf) [V], [aubio](https://aubio.org/manpages/latest/aubioonset.1.html) [V] | Onset = a detection function + peak picking; high-frequency content is efficient for percussive onsets; minimum inter-onset interval, silence gate | A zero-latency, high-passed pick detector |

### What we conclude

1. **Edges as fixed-length raised-cosine crossfades**, clamped to 45 % of the shortest segment: the gain
   always reaches its target. Fast open (≤ 1 ms, the next pick survives), close over `smooth`.
2. **Sync to the host's position**, not only its tempo: phase from `pos_beats` per sample (f64), anchored
   on the bar, so step 1 falls on the downbeat and loops / seeks stay in place.
3. **Patterns**: 16 steps, accents, swing, offset.
4. **Pick restart** on a high-passed fast / slow envelope difference: removes low-string ripple, ~1 ms
   detection.
5. **Foot control**: a momentary kill (hold to mute) and a restart, driven by golem's footswitches.

## 3. Design

- **Phase**: Beat with the transport playing → from `pos_beats` per sample, anchored on
  `bar_start_pos_beats`. Engage / Pick → a free accumulator at the host tempo (fallback 120 BPM; `rate`
  when `sync` = Free), reset on the trigger. Beat with the transport stopped → behaves as Engage.
- **Step gain**: `pattern` bit on → open for `length`; accent bit → full `depth`, otherwise `depth` × 0.6;
  bit off → closed for the whole step.
- **Swing**: each pair of steps lasts (1 + s)·T and (1 − s)·T.
- **Shapes**: Gate (square + crossfade edges), Sine, Triangle, Ramp up, Ramp down (tremolo / swells);
  depth applied in dB for the non-gate shapes, so a tremolo sounds even.
- **Pick detector**: 2nd-order high-pass (~1.5 kHz) → fast envelope (0.2 ms / 5 ms) and slow envelope
  (150 ms) → fires when fast − slow > rise(`sens`), the level is above floor(`sens`) and the detector is
  re-armed (hysteresis); 40 ms refractory. The JSFX's `sens` mapping is kept.
- **Engage**: the block switches on / off through its bypass parameter (`make_bypass`), so it sees a clean
  edge and restarts the pattern; `reset()` restarts it too.
- **Stereo**: `width` > 0 turns it into an autopan (right channel at phase + ½).
- **Zero latency.**

## 4. Parameters

Catalogue ids kept; new ones appended; no negative minimum.

| id | Name | Type | Range | Catalogue | Default | EXP | Role |
|---|---|---|---|---|---|---|---|
| `depth` | Depth | f | 0 – 100 % | same | 100 % | ✓ | |
| `length` | Length | f | 5 – 95 % | same | 50 % | ✓ | Open part of each step |
| `sync` | Sync | e | Free · 1/4 · 1/8 · 1/8T · 1/16 · 1/16T · 1/32 | same | 1/16 | | |
| `rate` | Rate | f | 1 – 30 Hz | same | 8 Hz | ✓ | When `sync` = Free |
| `trigger` | Trigger | e | Engage · Pick · Beat | same | Engage | | |
| `sens` | Sensitivity | f | 0 – 100 % | same | 50 % | | Pick detector |
| `smooth` | Smooth | f | 0 – 20 ms | same | 1 ms | | Edge crossfade, clamped to the segment; 0 = hard cut |
| `shape` | Shape | e | Gate · Sine · Triangle · Ramp Up · Ramp Down | new | Gate | | |
| `pattern` | Pattern | int | 1 – 65,535 | new | 65,535 (all steps) | | 16-step bitmask, bit 0 = step 1 |
| `steps` | Steps | int | 1 – 16 | new | 16 | | Pattern length |
| `accent` | Accents | int | 0 – 65,535 | new | 0 | | Accent bitmask |
| `swing` | Swing | f | 0 – 75 % | new | 0 % | | |
| `offset` | Offset | f | 0 – 100 % | new | 0 % | | Grid shift, in fractions of a step |
| `kill` | Kill | b | off / on | new | off | | Momentary: hold to mute (with the edge crossfade) |
| `restart` | Restart | b | off / on | new | off | | Each off → on edge restarts the pattern |
| `width` | Width | f | 0 – 100 % | new | 0 % | | Autopan (stereo layout only) |

Read-only (diagnostics, replacing the JSFX's witness sliders): `steps_count`, `picks_count`.

`pattern`, `steps` and `accent` are nih-plug `IntParam`s (65,535 is exact in a VST3's 64-bit normalised
value). **To agree with golem**: whether golem's UI edits a step grid; until then the patterns below ship
as block presets.

## 5. Applications

| Use | Settings to start from | Feature that matters |
|---|---|---|
| Kill switch by foot (Morello, Buckethead) | `kill` on a momentary footswitch, `smooth` 0 – 1 ms | Momentary mute, hard or de-clicked |
| Stutter locked to the song | `trigger` Beat, `sync` 1/16, `length` 50 %, `depth` 100 % | Phase from the host's position: step 1 on the downbeat |
| Stutter that restarts with each chord | `trigger` Pick, `sync` 1/16, `sens` 50 % | Zero-latency pick detector |
| Helicopter | `trigger` Engage, `sync` Free, `rate` 12 Hz, `length` 40 % | |
| Trance gate | `trigger` Beat, `sync` 1/16, `pattern` e.g. x.xx.x.x x.xx.xx. (as bits), `smooth` 3 ms | Step pattern |
| Accented groove | pattern all on, `accent` on steps 1, 5, 9, 13, `depth` 70 % | Accents: unaccented steps cut less |
| Swung slicer | `sync` 1/8, `swing` 30 % | |
| Synced tremolo | `shape` Sine or Triangle, `sync` 1/8, `depth` 60 % | (For amp tremolos, gfx-tremolo) |
| Reverse-like swells | `shape` Ramp Up, `sync` 1/4 | |
| Auto-pan stutter | `width` 100 % | Stereo layout |
| Speed on the pedal | EXP on `rate` (Free) or on `length` | |

## 6. Bench suite (on top of gfx-bench's common checks)

| Check | Pass |
|---|---|
| Edges reach their target | 1/32 at 200 BPM, `smooth` 20 ms: the gain still reaches 1 and 1 − depth on every step |
| Hard cut | `smooth` 0: a single-sample edge |
| Sync | host at 120 BPM, playing from bar 3.2: step 1 on every downbeat ± 1 sample; loop and seek stay aligned |
| Swing | step pair lengths (1 ± s)·T |
| Pick restart | funk.wav and crunch.wav: one restart per pick, none on low-string ripple, ≤ 2 ms after the onset |
| Engage | bypass → on: the pattern starts at step 1 |
| Kill | momentary mute with crossfade edges, no click |

## As coded: dormant bypass (2027-01-01)

Asked by golem-rack after gfx-fuzz ran its circuit bypassed (gfx-bench before, 48 kHz: transparent, but 78 ns
/ frame bypassed against 78 playing).
- Once the 5 ms linear engage fade reaches the dry, nothing runs (pattern, pick detector, smoothers):
  the buffers are left as they are, the output is the input bit for bit 5.0 ms after the switch
  (`tests::dormant`, blocks 32 – 128, L = R and L ≠ R, depth and sync moved while bypassed). Decided per
  sample. Bypassed 0.3 ns / frame against 176 on (test, block 128); gfx-bench 0 vs 90 ns.
- The 5 ms fade out keeps the pattern as it plays (no structural crossfade exists; the knobs' smoothers
  cost nothing): the old renders stay bit for bit (`never_dormant`).
- Engaged (bypass off): the knobs land at once, the pick detector and the output slew start from rest,
  then the engage restarts the pattern at step 1 as it always did. Beat-synced with the transport
  playing, the phase comes from the host: 10 ms after the engage the woken pedal renders bit for bit as
  the pedal on all along (`woken_in_beat_sync_follows_the_transport`). Held note (110 + 220 Hz, −11 dBFS,
  1/16 at depth 80): within 1 dB at once (step 1 is open); step 0.0059 (steady 0.0059); below 20 Hz
  0.0101 against 0.0129 for the switch to bypass.
- Arrival: while only silence (peak < −50 dBFS) came in since reset, the bypass switches at once, the
  knobs land and the step settings latch at once. Golem's arrival (−90 … −60 dBFS floor or DC, the scene,
  a note): bypassed, dormant within the first block; on, worst block ≤ 29 µs (steady ≤ 18 µs); a
  −40 dBFS floor is heard: dormant after the fade (5.3 – 6 ms).
- Goldens: `renders_are_bit_identical_to_before_the_stepclock_move` holds with `never_dormant`; with the
  dormant bypass the same renders move only after the engage that follows a settled bypass (44.1 and
  48 kHz: the detector restarts from rest instead of where it ran bypassed; new hash in
  `renders_with_the_dormant_bypass`, and `renders_move_only_after_a_dormant_wake` checks every sample
  before the wake bit for bit).
