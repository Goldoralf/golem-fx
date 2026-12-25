p='/home/raph/code/golem-fx/gfx-seqfilter/README.md'
s=open(p).read()
def rep(a,b,n=1):
    global s
    assert s.count(a)==n, (s.count(a),a[:70])
    s=s.replace(a,b)
# params
rep("""| `type` | Type | enum | Low-pass · Band-pass · High-pass · Notch · Peak | Low-pass | | | 10 ms crossfade | Filter response (the first three in gfx-autowah's order) |""",
"""| `type` | Type | enum | Low-pass · Band-pass · High-pass · Notch · Peak | Low-pass | | | 10 ms crossfade | Filter response (the first three in gfx-autowah's order). Notch does not self-oscillate audibly |""")
rep("""| `poles` | Poles | enum | 2 · 4 | 4 | | | 12 or 24 dB / oct (gfx-autowah's labels) |""",
"""| `poles` | Poles | enum | 2 · 4 | 4 | | | 12 or 24 dB / oct (gfx-autowah's labels). Notch and Peak are 2-pole in SVF and Clean |""")
rep("""Saturation into the filter, 0 – +30 dB pre-gain, level-compensated (contract id) |""","""Saturation into the filter, 0 – +24 dB pre-gain, level-compensated (contract id) |""")
rep("""| `rate` | Rate | float | 0.1 – 30 | 8 | Hz | Steps per second when `sync` is Off. EXP ✓ |""",
"""| `rate` | Rate | float | 0.1 – 30 | 8 | Hz | Steps per second when `sync` is Off (gfx-killswitch's id and unit; its 1 – 30 Hz widened downwards for slow S&H). EXP ✓ |""")
rep("""| `order` | Order | enum | Forward · Reverse · Ping-pong · Random | Forward | | Playback order; Random is seeded (reproducible) |""",
"""| `order` | Order | enum | Forward · Reverse · Ping-pong · Random · Pendulum · Walk | Forward | | Playback order (`stepclock`'s six, gfx-arp's list and order); Random and Walk are seeded (reproducible). The LFO ignores it |""")
rep("""| `sens` | Pick Sensitivity | float | 0 – 100 | 50 | % | Pick trigger only (gfx-killswitch's mapping). `setup_only` |""",
"""| `sens` | Pick Sensitivity | float | 0 – 100 | 50 | % | Pick trigger only (gfx-killswitch's mapping). `setup_only` |
| `restart` | Restart | bool | | off | | Each off → on edge restarts the pattern at step 1 (Engage / Pick). gfx-killswitch's id: a plain bool, not a gesture |""")
rep("""| `slide` | Slides | int | 0 – 65,535 | 0 | | Bitmask: the step glides into its value over the whole step, no contour retrigger |""",
"""| `slide` | Slides | int | 0 – 65,535 | 0 | | Bitmask, on the outgoing step: the next step played glides to its value over its whole length, no contour retrigger |""")
rep("""| `glide` | Glide | float | 0 – 100 | 0 | % of a step | Portamento between steps (1 ms floor); 100 % = straight ramps (a drawn LFO), smooth random. EXP ✓ |""",
"""| `slew` | Slew | float | 0 – 100 | 0 | % of a step | Portamento between steps (1 ms floor); 100 % = straight ramps (a drawn LFO), smooth random. EXP ✓. Not `glide`: that id is in ms in gfx-pitch and gfx-arp |""")
rep("""**Gestures** (`gesture: true`, default off, never stored on; groups.json `gestures`)

| id | Name | Kind | Default | Help |
|---|---|---|---|---|
| `hold` | Hold | bool | off | Momentary: freezes the filter where it is; the clock runs on, release rejoins the grid |
| `restart` | Restart | bool | off | Each off → on edge restarts the pattern at step 1 (Engage / Pick) |""",
"""**Gesture** (`gesture: true`, default off, never stored on; groups.json `gestures`)

| id | Name | Kind | Default | Help |
|---|---|---|---|---|
| `hold` | Hold | bool | off | Momentary: freezes the filter on the sounding step; the clock runs on, release rejoins the grid at the next step |""")
rep("""53 parameters + 2 meters. `setup_only`: `sens`, `sing`. groups.json `depends`: `rate` → `sync` = Off;
`sens` → `trigger` = Pick; `lfo_shape` → `source` = LFO; `s1` … `s16`, `pattern`, `slide` → `source` =
Sequence.""",
"""53 parameters + 2 meters. `setup_only`: `sens`, `sing`. groups.json `depends`: `rate` → `sync` = Off;
`sens` → `trigger` = Pick; `lfo_shape` → `source` = LFO; `s1` … `s16` → `source` = Sequence. (`pattern` and
`accent` act in every source: they fire the contour and the S&H draws; `slide`, `slew` and `quantize` act in
Sequence and Random; `depends` takes one value, so they are not greyed.)""")
rep("""ids** keep that pedal's meaning (`pattern`, `accent`, `steps`, `swing`, `trigger`, `sens`, `restart`,
`rate`).""","""ids** keep that pedal's meaning (`pattern`, `accent`, `steps`, `swing`, `trigger`, `sens`, `restart`,
`rate`). `s1` … `s16`, `order`, `hold` and the `step` meter are shared with gfx-arp (same forms).""")
rep("""| `step` | Step | 0 – 16 | The sounding step, 1 – 16 (0 = bypassed): the playhead of golem's step grid |""",
"""| `step` | Step | 0 – 16 | The left channel's sounding step, 1 – 16 (0 = bypassed): the playhead of golem's step grid |""")
# generic `glide` -> `slew`
import re
n=s.count('`glide`'); s=s.replace('`glide`','`slew`')
s=s.replace('"glide": ','"slew": ').replace('"glide","lfo_shape"','"slew","lfo_shape"')
# applications
rep("""| S&H burble (70s filter pedals) | Random, SVF LP2, `reso` 70, `slew` 0, 1/16 | Seeded S&H on the host grid |""","""| S&H burble (70s filter pedals) | Random, SVF LP2, `reso` 70, `slew` 0, 1/16 | Seeded S&H on the host grid |""")
rep("""| Smooth random drift on pads | Random, `slew` 100, 1/4, `depth` 60 | Glide turns S&H into smooth random |""","""| Smooth random drift on pads | Random, `slew` 100, 1/4, `depth` 60 | `slew` turns S&H into smooth random |""")
# catalogue / integration
rep("""Self-oscillates musically above 90 % resonance. About 0.15 µs per sample.\"""","""Self-oscillates musically above 90 % resonance. About 0.2 µs per sample.\"""")
rep("""0) and three toggles that read and write the bitmasks `pattern` (fire), `accent` and `slide` (bit i − 1).""",
"""0) and three toggles that read and write the bitmasks `pattern` (fire), `accent` and `slide` (bit i − 1;
  a slide toggle draws its ramp towards the next column). It is the widget gfx-arp describes (its README
  §5.3), with a float column value and a Slide row in place of Tie.""")
rep("""- **Footswitch gestures**: `hold` (momentary) and `restart` (momentary), never stored on in a scene.""",
"""- **Footswitch**: the gesture `hold` (momentary, never stored on in a scene), and `restart` as
  gfx-killswitch's (a bool golem pulses; storing it changes nothing, only its edge acts).""")
# presets
rep('"pattern": 65535, "accent": 1089, "slide": 8324, "trigger": "Beat"},','"pattern": 65535, "accent": 1089, "slide": 4162, "trigger": "Beat"},')
rep('"notes": "Accents on steps 1, 7, 11; slides into 3, 8, 14. Best after a fuzz: the filter needs harmonics to carve"}','"notes": "Accents on steps 1, 7, 11; slide bits on 2, 7, 13 (into 3, 8, 14). Best after a fuzz: the filter needs harmonics to carve"}')
rep('{"id": "step-funk-eighths", "type": "seq-filter", "name": "Eight-step funk band-pass", "desc": "Bright band-pass stepping through eight positions per bar-half: the modeler step-wah sound on clean funk"',
    '{"id": "step-funk-eight", "type": "seq-filter", "name": "Eight-step funk band-pass", "desc": "Bright band-pass stepping through eight positions every half bar: the modeler step-wah sound on clean funk"')
rep('"desc": "A notch stepping through the mids in 16ths, the right channel half a pattern behind: hollow, swirling chords"','"desc": "A notch stepping through the mids in 16ths, the right channel half a pattern ahead: hollow, swirling chords"')
D='"s1": 24, "s2": 0, "s3": 12, "s4": 0, "s5": 19, "s6": 0, "s7": 12, "s8": 7, "s9": 24, "s10": 0, "s11": 12, "s12": 19, "s13": 0, "s14": 12, "s15": 7, "s16": 0'
rep('"env_dest": "Depth", "env_amt": 80, "env_sens": 50, "sync": "1/16", "trigger": "Beat"}}','"env_dest": "Depth", "env_amt": 80, "env_sens": 50, "sync": "1/16", "steps": 16,\n   '+D+', "trigger": "Beat"}}')
rep('"stereo_phase": 180, "slew": 30, "sync": "1/16", "trigger": "Beat"}}','"stereo_phase": 180, "slew": 30, "sync": "1/16", "steps": 16,\n   '+D+', "trigger": "Beat"}}')
rep("""is stored on. Patterns are written as their bitmasks (bit 0 = step 1).""","""is stored on. Patterns are written as their bitmasks (bit 0 = step 1; a `slide` bit sits on the outgoing
step). A Sequence preset writes its steps even when they are the defaults (presets/README: the parameters
the sound depends on).""")
rep("""guitar; a mechanical""","""guitar; a mechanical""",0) if False else None
rep("""Funk step band-pass (the modeler "Seeker" sound) | SVF BP2, `steps` 8, 1/16, `reso` 60, `depth` 100 | Steps < 16, band-pass on a clean DI |""","""Funk step band-pass (the modeler step-wah sound) | SVF BP2, `steps` 8, 1/16, `reso` 60, `depth` 100 | Steps < 16, band-pass on a clean DI |""")
rep("""they can be authored""","",0) if False else None
# ai.json
rep('"cpu_note": "estimate 0.15 us/sample mono at 48 kHz (Ladder or SVF, 2x below 80 kHz), Clean 0.05; to be measured",','"cpu_note": "estimate 0.2 us/sample mono at 48 kHz (Ladder; SVF 0.13, Clean 0.1; 2x below 80 kHz); to be measured",')
# groups
rep('{"id":"clock","name":"Clock","custom":null,"params":["sync","rate","steps","swing","order","trigger","sens"]},','{"id":"clock","name":"Clock","custom":null,"params":["sync","rate","steps","swing","order","trigger","sens","restart"]},')
rep('{"id":"output","name":"Output","custom":null,"params":["stereo_phase","bypass","hold","restart"]}]`,\n  `gestures: ["hold", "restart"]`, and the `depends` of §3.','{"id":"output","name":"Output","custom":null,"params":["stereo_phase","bypass","hold"]}]`,\n  `gestures: ["hold"]`, and the `depends` of §3.')
# bench
rep("""| Clean = `vcf` | Clean voice, every type × poles, against gfx-dsp `vcf` driven directly: bit-identical |""","""| Clean = `vcf` | Clean voice, Low-pass / Band-pass / High-pass × poles, at 96 and 192 kHz (1×), against gfx-dsp `vcf` driven directly: bit-identical |""")
rep("""| Core vs Newton reference | §2.10 row 1: harmonics 2 – 7 within 1 dB, self-oscillation pitch within 3 c |""","""| Core vs converged reference | §2.10 row 1: harmonics 2 – 7 within 1 dB, untabled self-oscillation pitch within 3 c of the reference's |""")
rep("""−3 dB point within 2 % of `cutoff` (LP / HP), BP peak 0 dB ±0.5 at fc at reso 0, notch depth ≥ 30 dB,""","""−3 dB point within 2 % of `cutoff` (LP / HP; SVF and Clean at 2 poles, reso 0 being Q 0.5, are read at their −6 dB point), BP peak 0 dB ±0.5 at fc at reso 0 in Ladder and SVF (Clean: `vcf`'s, Q), notch depth ≥ 30 dB at fc in every voice and both Ladder slopes, Peak 1 / (1 − reso / 90 %) ±0.5 dB at fc in Ladder and SVF,""")
rep("""| **Tuning** | Self-oscillation within ±5 c of `cutoff`, 80 Hz – 5 kHz, reso 92 / 96 / 100 %, both voices ([A] uncorrected: up to −38 c) |""","""| **Tuning** | Self-oscillation within ±5 c of `cutoff`, 80 Hz – 5 kHz, reso 92 / 96 / 100 %, both voices, f_i 88.2 / 96 / 176.4 / 192 kHz ([P] untabled: Ladder −9 / −25 / −39 c, SVF −0.2 / −1.8 / −4.7 c, the same at every cutoff within 2 c) |""")
rep("""| Self-oscillation level | Peak ≤ −6 dBFS at `drive` 0, `level` 0, every type / voice |""","""| Self-oscillation level | Peak between −18 and −6 dBFS at `drive` 0, `level` 0, reso 100 %, in Low-pass, Band-pass, High-pass and Peak of Ladder and SVF; Notch: its fundamental ≥ 30 dB under the Low-pass's |""")
rep("""| Gated | Reso 100 %: rings while the input is above −55 dBFS; ≤ −90 dBFS 1 s after the input stops. Free: keeps oscillating, steady within 1 dB |""","""| Gated | Reso 100 %, cutoff 80 Hz and 1 kHz: rings while the input is above −55 dBFS; ≤ −90 dBFS 1 s after the input stops. Free: keeps oscillating, steady within 1 dB |""")
rep("""| **Aliasing** | §1.5 cases with the real half-band: worst alias ≤ −70 dBc at 44.1 / 48 kHz; ≤ −70 at 96 / 192 (1×) |""","""| **Aliasing** | §2.10 row 2 (1,235 Hz and 2.5 kHz sines at −6 dBFS, `drive` 0 and 100 %, the §1.5 filter cases, aliases below 20 kHz): ≤ −70 dBc, ≤ −65 dBc for 2.5 kHz at `drive` 100 %, at 44.1 / 48 kHz and at 96 / 192 (1×). Clean is measured on the same rows |""")
rep("""| **Step clicks** | §2.10 row 4: HF burst at each edge within gfx-killswitch's edge bound at reso 89 / 100 % |""","""| **Step clicks** | §2.10 row 4: HF burst at each edge ≤ −50 dB re the output peak (gfx-bench's click bound) at reso 89 / 100 % |""")
rep("""| Swing, order | Step pair lengths (1 ± s)·L ±1 sample; Reverse / Ping-pong index sequences exact; Random seeded (null) and never repeats a step back to back |""","""| Swing, order | Step pair lengths (1 ± s)·L ±1 sample; Reverse / Ping-pong / Pendulum index sequences exact; Random and Walk seeded (null); Random never repeats a step back to back when `steps` ≥ 3 |""")
rep("""slide bits glide over the whole step, no contour retrigger |""","""a slide bit on step i makes the next step played glide over its whole length, no contour retrigger |""")
rep("""| Stereo | `stereo_phase` 0: L = R bit-identical; 180°: R reads p + N / 2 |""","""| Stereo | `stereo_phase` 0: L = R bit-identical; 180°: R reads p + N / 2 (Random: R plays the left's sequence N / 2 steps early) |""")
rep("""| CPU | ≤ 0.5 µs / sample mono at 48 kHz for Ladder and SVF (estimate 0.15), Clean ≤ 0.1; reported at 96 / 192 |""","""| CPU | ≤ 0.5 µs / sample mono at 48 kHz for Ladder and SVF (estimate 0.2 and 0.13), Clean ≤ 0.2; reported at 96 / 192 |""")
rep("""secant against the Newton reference at drive 100 % |""","""the core against the converged reference at drive 100 % |""")
rep("""## 10. Open questions""","""## 10. Open questions (as asked by the design; answered in the Review below)""")
rep("""- **Hold**""","",0) if False else None
open(p,'w').write(s)
print('ok', n)
