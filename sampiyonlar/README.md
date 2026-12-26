# Champions

One `.npz` per body: `insansi` (humanoid, five stages of one run), `raptor`, `dortayakli`
(quadruped), `kanguru` (kangaroo), `tirtil` (caterpillar). They hold only what a replay needs:
`rules` (fingerprint), `brain` (genome version), `genomes`, `gen` (also the seed of the terrain and
of the humanoid's pushes), `dist` in metres, `support` (share of the balance support, 0-1), `rough`
(bumpy ground), `names` and `hue` (display). Stages run from old to new; the last one is the champion.

## Export

    python -m evrim.export <folder> [body ...]

replays every stage and writes `<body>-<generation>.npz`. If a fingerprint does not match or a replay
does not give the stored distance to the last bit, it says so and writes nothing. (Another CPU or
another build of the physics library may round differently.)

T = control steps (60 Hz), B = body parts, N = neurons on the chip, I = input channels, M = motors.
Units are metres, seconds, radians. x points forward, y up, angles are counter-clockwise.

| Field | Content |
|---|---|
| `format`, `key`, `name`, `gen`, `support`, `rough`, `rules` | file format (1), body key, display name (may be empty), generation, support, terrain, fingerprint |
| `dist`, `time`, `standing`, `dt` | distance, seconds until the end or the fall, still up at the end, 1/60 s |
| `pose` | (T+1, B, 3) x, y, angle of every part; row 0 is the start |
| `contact`, `contact_names` | (T+1, sensors) 0/1 ground contact and the part each column belongs to; feet are `ayak`, `parmak` (toes), `pençe` |
| `part_names`, `part_kind`, `part_side`, `part_tone` | part labels; side is far, mid or near (drawing order); tone is the colour class of the humanoid |
| `part_a`, `part_b`, `part_ra`, `part_rb` | capsule ends in the part's own frame and the radius at each end (tapered if they differ) |
| `circles` | extra circles: part, x, y, radius |
| `decor`, `decor_tone` | drawn-only tapered capsules: part, ax, ay, bx, by, ra, rb; colour class |
| `joint_names`, `joint_driven`, `joint_parent`, `joint_child`, `joint_at` | all hinges; driven by the brain or only sprung; part indices; position in the parent's frame |
| `ground_x`, `ground_y` | ground line; its surface is 0.02 m above it |
| `neuron_kind` | label of each of the I+N columns of `test_spikes`: in, tempo, ring, inter, motor |
| `weight`, `exponent` | (N, I + hidden) target × source; 0 means no synapse. A spike adds `weight << exponent` (the chip's own exponent is 7 less) |
| `bias`, `decay_u`, `decay_v`, `refractory` | per neuron; decay in 1/4096 per tick, refractory in ticks |
| `threshold`, `brain_v0` | firing threshold; membrane at the start (current, refractory counters and input accumulators start at 0) |
| `input_step`, `motor_rest`, `motor_trace`, `motor_names`, `tick_ms` | encoder and decoder constants, joint of each motor neuron, tick length |
| `test_sense`, `test_ticks` | first 3 s, or less if it falls: sensor values 0-1 per control step, ticks in that step |
| `test_spikes` | (ticks, I+N) every spike; the first I columns are the input spikes |
| `test_motor` | (steps, M) decoded command, -1 to 1 |

## One tick

1. Encoder: `acc += round(sense · input_step)`; if `acc >= threshold`: spike, `acc -= threshold`.
2. `u = u·(4096 - decay_u)/4096 + Σ (weight << exponent)` over the spikes of the **previous** tick,
   wrapped to signed 24 bit; `v = v·(4096 - decay_v)/4096 + u + bias`, clamped to ±(2^23 - 1).
   Both divisions round toward zero.
3. If the refractory counter is above 0: `v = 0`, count down. Else if `v > threshold`: spike, `v = 0`,
   counter = `refractory`.

After each control step, for every motor: `trace += motor_trace · (spikes · motor_rest / ticks - trace)`,
starting at 1; the command is `trace - 1`, clipped to ±1. `round` is to the nearest even integer on ties.
`tests/test_disa_aktarma.py` does exactly this from a file and compares every spike.
