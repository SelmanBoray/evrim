# EVRİM: creatures that teach themselves to walk
*[Türkçe](README.tr.md)*

![An evolved human walking while its spikes stream past](docs/yuruyus.gif)
*Recorded from the game in real time: the humanoid champion with its spiking brain (generation 148,
18.4 m in 15 seconds, no outside support). The strip at the bottom shows every spike of its brain as
it happens, from the senses (top) to the motor neurons; on the right the same brain is drawn as a
chip whose cells light up as they fire.*

Nobody tells these creatures how to walk. Each one starts with a randomly wired **spiking
neural network** for a brain and a body made of real physics: capsule limbs with mass,
joint limits and muscles of limited strength. The brain follows the rules of Intel's Loihi 1
neuromorphic chip: integer neurons, 8-bit weights, and nothing but 0/1 spikes between
neurons. **It is a simulation; it has never been run on real neuromorphic hardware.** The
creatures get 15 seconds each. Parents are chosen by score: the distance covered minus a small
price for spiking, and for the humanoid the way it walks as well. Brains that are not chosen
disappear. Over some tens of generations, ways of
walking and crawling show up on their own.

*Evrim* is Turkish for "evolution". Python, a genetic algorithm, a chip simulation written
in numpy and the [pymunk](https://www.pymunk.org/) (Chipmunk2D) physics engine; no machine
learning library, no gradients and no hand-written gait.

![The watch screen during a humanoid run](docs/izleme.png)
*The watch screen, generation 241 of a humanoid run: the whole population runs side by side. Below
are the live spikes and foot contacts of the leader, or of the creature you click; on the right the
progress graph, its brain as a chip, the leaderboard and a chronicle of milestones. (The interface
text is in Turkish.)*

## Run it

Python 3.12 or newer. On Windows:

```bash
python -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\python -m evrim
```

After installing, `EVRIM.bat` starts it with a double click. On macOS or Linux use
`.venv/bin/python` in the same commands. The project started on Windows; the tests of this
version were run on Linux with Python 3.14.

The game opens full screen at a 1920×1080 logical resolution. Set the environment variable
`EVRIM_PENCERE=1` to start in a 1600×900 window instead; F11 switches at any time.

Pick a body on the menu (left click or keys 1–5 continue a saved run, right click starts
from scratch and replaces the saved run). Hovering over a card shows its saved champion walking
with its live spikes. Progress is saved to `kayitlar/snn/<body>.npz` after every watched
generation, every 10 generations in turbo mode, and when you return to the menu or quit.

A champion repeats its run only under the rules it evolved with. Each save therefore carries
a fingerprint computed from the brain, physics, body and task rules. If the rules have changed or
the file cannot be read in full, the game does not continue that save: it renames it to `<body>-eski-1.npz` ("eski" means old), says
so on screen and starts a new run.

**Without a window**, for measurements:

```bash
.venv\Scripts\python -m evrim.headless insansi 80          # body, number of generations
.venv\Scripts\python -m evrim.headless dortayakli 50 --rough --tohum 7
```

Body keys: `insansi` (humanoid), `raptor`, `dortayakli` (quadruped), `kanguru` (kangaroo),
`tirtil` (caterpillar). Per generation it prints best and mean distance, survivors, mean
firing rate, spike price and surviving family count, and at the end the champion's spikes,
synaptic operations and energy estimate. It does not write a save file. `--tohum` sets the
seed and makes a run repeatable, `--isci` limits the number of worker processes.

**Ready-made champions:** `sampiyonlar/` holds one champion per body, and five stages of the
humanoid's run from the first generation to the last. This command replays them, checks that each
one repeats its distance to the last bit, and writes their motion, body geometry, integer network
and a test vector for the brain as `.npz` files, for use in other programs:

```bash
.venv\Scripts\python -m evrim.export out
```

The fields are described in [sampiyonlar/README.md](sampiyonlar/README.md).

**Tests:** `.venv\Scripts\python -m unittest`

## Five bodies

![The menu with five body plans](docs/menu.png)
*The menu with the runs the champions in `sampiyonlar/` come from: each card shows the generation
that comes next and the run's champion or record. The mouse is over the humanoid, so its champion is
walking and its spikes run along the bottom.*

| Body | Joints | Spike inputs | Neurons | Genome size |
|---|---|---|---|---|
| Humanoid | 11 + 3 sprung | 64 | 40 | 1119 |
| Raptor | 9 | 48 | 38 | 848 |
| Quadruped | 8 | 46 | 37 | 779 |
| Kangaroo | 4 | 28 | 33 | 941 |
| Caterpillar | 5 | 36 | 34 | 1142 |

The humanoid is 1.75 m and 73 kg, with segment lengths, masses, joint ranges and strengths that
follow typical published human figures (the works are named in `bodies.py`), but they were not
checked against the publications one by one. Its brain drives waist, hips, knees, ankles, shoulders
and elbows; neck and toes are passive springs.

The kangaroo and the caterpillar have no left and right side, so their brains cannot be
mirrored and their genomes are longer. Every run starts from different random brains and may
find a different (sometimes stranger) way to move.

**The humanoid, measured.** Six runs with different seeds (201-206), 200 generations each, flat
ground, champions that walk without support:

| Seed | 201 | 202 | 203 | 204 | 205 | 206 |
|---|---|---|---|---|---|---|
| Distance (m) | 15.9 | 18.4 | 20.0 | 10.0 | 20.4 | 19.3 |
| Upright (s, of 15) | 15 | 15 | 15 | 7.4 | 12.1 | 13.4 |

All six alternate their legs and bend their knees; three of the six stay up for the full 15 seconds.
The arms still look unnatural. The champion shipped here is that of seed 202. It is not robust; see
[Limits](#limits). Early generations are held by a balance support that fades (see Evolution).

**The animals, measured.** 40 generations per body, six seeds, flat ground; the longest distance
reached per run, as mean and standard deviation over seeds, in metres. "Tanh" is the project's old
non-spiking brain, measured with the same bodies, seeds and number of generations. The humanoid is
not in this table: it was measured with an older, simpler body and scored by distance only, and
those numbers cannot be compared with the ones above.

| Body | Spiking, best | Tanh, best | Spiking, gen. mean | Tanh, gen. mean | Firing | Energy estimate |
|---|---|---|---|---|---|---|
| Raptor | **33.4** ± 13.1 | 22.9 ± 3.0 | 15.5 | 4.6 | 20.2 Hz | 2.1 µW |
| Quadruped | **47.0** ± 5.0 | 30.3 ± 6.8 | 31.3 | 10.0 | 18.7 Hz | 2.0 µW |
| Kangaroo | 29.1 ± 6.0 | **35.7** ± 8.7 | 12.0 | 8.2 | 11.7 Hz | 1.6 µW |
| Caterpillar | 12.8 ± 4.8 | 11.3 ± 2.4 | 9.5 | 7.2 | 13.9 Hz | 1.8 µW |

The generation mean covers all 96 creatures of generation 40; firing (mean of hidden and
motor neurons) and energy are those of the champions. The quadruped's gain is clear. The
raptor's mean is higher but its seeds scatter widely (19-49 m), and the differences for the
kangaroo and the caterpillar are not settled by this many seeds.

The champions in `sampiyonlar/` come from longer runs of 60 generations, the better of two per
body: raptor 57.5 m (it falls after 14.7 s), quadruped 49.6 m, kangaroo 33.3 m, caterpillar 11.4 m.

The comparison does not isolate "spikes versus tanh": the spiking brain also brings a
mirrored genome, sparse wiring and adaptive mutation. With an earlier tuning of the spiking
brain (25 generations, three seeds), switching the mirroring off took the quadruped from 41.8 m
to 28.6 m and the raptor from 19.9 m to 17.5 m.

Controls, animals of the table: with the sensory spikes cut, champions with legs average only 0.2-6 m
and the caterpillar stays where it is; with the tempo neuron silenced, raptor and kangaroo average
about 1 m, quadruped and caterpillar about 5 m. The five champions shipped here, one run each: without
senses the humanoid falls after 0.6 s, the quadruped still makes 16.1 m and the others 1-6 m; without
the tempo neuron none gets further than 1.3 m. So both the senses and the on-chip rhythm are really
in use.

## How it works

**Physics.** Every limb of the animals is a capsule (a line segment with a radius) with its own
mass, and what you see on screen is what collides. The humanoid's limbs are tapered capsules; its
clothes, hair, nose and neck are only drawn and reach at most 1-2 cm beyond the colliding shape. Joints
have angle limits and a torque limit (the muscle strength, e.g. 8 N·m between caterpillar segments).
The humanoid's muscles differ by direction (a hip pulls the thigh forward with 150 N·m and back with
260 N·m), weaken as they shorten faster and follow a command with a lag of 70 ms. The brain runs at 60 Hz, the physics at 180 Hz (3 substeps). Each creature lives
in its own pymunk space, so they never bump into each other and collision checks do not
grow quadratically with population size.

**Brain.** Loihi 1's leaky integrate-and-fire neuron, in integer arithmetic:

```
u ← u·(4096-δu)/4096 + Σ J·spike        current, signed 24 bit
v ← v·(4096-δv)/4096 + u + bias         membrane, signed 24 bit
v > threshold  →  spike, v = 0, refractory
```

The remaining value is rounded toward zero, and a spike fired in one tick arrives in the
next. Weights are signed 8-bit; as in the chip's mixed-sign synapses the mantissa is 2w and
the charge is J = mantissa·2^(6+e), with e shared by a group. A tick is 2 ms, so there are
8-9 ticks per control step (60 Hz). Loihi's tick length is variable; 2 ms is our choice.

```
senses ─encoder→ spike inputs ─┬→ 12 interneurons (recurrent) ─┬→ motor neurons ─decoder→ target angles
                     tempo → ring of 16 ───────────────────────┘   (1 per joint)
```

- *Senses become spikes.* Joint angles and speeds, and the trunk's tilt, spin, two speeds
  and height are split into separate inputs for the positive and negative direction; each
  sensing limb adds ground contact. Magnitude is firing rate (at most 250 Hz).
- *Rhythm arises on the chip.* The brain receives no sine. A tempo neuron charges on a
  constant bias current and fires; each of its spikes moves a token one step around a ring
  of 16 neurons, and 16 spikes make one gait cycle. The bias is a gene (0.4-4 Hz), and the
  senses also connect to the tempo neuron and can speed the rhythm up or hold it. The ring's
  own wiring is fixed; all weights from the ring to interneurons and motor neurons evolve.
- *Spikes become muscle commands.* A motor neuron at rest fires at 62.5 Hz, which means
  command 0, the starting pose. Silence is -1 and double the rate is +1, the joint limits.
  A low-pass trace of about 24 ms turns the spikes into an angle, and a servo drives the
  joint there within its torque and speed limits.

Encoder, decoder and servo are off the chip. On-chip learning (STDP), synaptic delays,
dendritic compartments and noise are not used. A brain fits in one 1024-neuron core; with one
brain per core, the population of 96 would fit in a single 128-core chip.

**Counting spikes and energy.** Every spike is counted, and every synapse it reaches is counted
when the spike arrives there, one tick after it was fired.
Energy is estimated at 23.6 pJ per synaptic operation and 81 pJ per neuron update. These
figures are attributed to Davies et al. 2018 (IEEE Micro,
[doi 10.1109/MM.2018.112130359](https://doi.org/10.1109/MM.2018.112130359)) but were not
checked against the paper itself. The result is an estimate: it leaves out leakage, the
embedded processors, the encoder and I/O, and counts every neuron as active in every tick.

**Evolution.** The genes are the chip's own integers: weights and biases. This table is for the four
animals; the humanoid's differences follow below it.

| | |
|---|---|
| Population | 96 |
| Start | sparse random brains; a gain per brain spreads them from calm to manic |
| Mirror | for bodies with a left and right side the genome is half a brain; the other half is its mirror image and listens to the ring half a cycle ahead |
| Selection | by score: tournament of 3, the better of two winners is the main parent |
| Elitism | the 3 best scores copied unchanged |
| Crossover | probability 0.75, uniform over whole neurons (incoming weights and bias move together) |
| Mutation | 3 % of existing genes get a Gaussian step, 0.3 % a big jump; 1 % of absent synapses are born, 0.5 % of present ones pruned; the step size is inherited and evolves too |
| Score | distance travelled forward in 15 s minus a spike price (0.01 m per Hz of mean firing rate of the hidden and motor neurons) |

The firing rate is averaged over the ticks a creature was alive, so the silence after a fall does
not make it cheaper. Falling can still change the price: a brain that would have fired more later
on pays less if it falls early. Metres on screen are plain distance without the price, and the
record of an animal belongs to whoever went furthest; a slightly shorter but quieter run can still
be the better parent.

**The humanoid's task is walking, not distance.** No gait, example or timing is given, but the score
asks for more than metres (`Walk` in `sim.py`):

| | |
|---|---|
| Gain | metres covered in steps while upright, plus 0.1 m per second on its feet. A stretch counts in full when the rear foot passes the other one, its ankle 10 cm higher, and lands 30 cm ahead; less counts in proportion, and without steps only a tenth counts. Leaning more than 10° reduces it, speed above 1.6 m/s is not counted |
| Cost | effort of all joints, effort of shoulders and elbows, leaning on joint limits |
| Score | gain² / (gain + cost), minus the same spike price |
| Champion | the best score, not the longest distance; on screen it is called "şampiyon" (champion) instead of "rekor" (record), with the metres it really covered. A walk without support always beats one with it |
| Support | a spring that helps to keep the pelvis upright. It drops by 4 percentage points in each generation in which at least 10 creatures score 3 or more, and never comes back |
| Pushes | 4 small pushes (up to 0.1 m/s) per life, the same for everyone in a generation |
| Selection | tournament of 3 with full support, growing to 7 without; 30 % of the score is inherited from the parent |
| Elitism | grows from 3 to 8 |
| Crossover | falls from 0.75 to 0.2 |
| Mutation | half of the changes above are kept with full support, a tenth without |
| Islands | until generation 60 the population is 4 separate groups, each with its own elites |

An animal "falls" when its torso touches the ground or sinks below a height set per body
(this stops bipeds from learning to crawl). The humanoid falls when its head, chest, pelvis or a
forearm touches the ground, when it leans more than 60° or when its pelvis sinks below 0.70 m. A fallen creature freezes and keeps the distance
it had reached. The caterpillar cannot fall.

**Families.** Each of the 96 founders gets a surname and a colour. A child carries the
surname of its better-scoring parent, with a small colour drift, so the bar under the leaderboard
shows which family is taking over the population, sometimes until only one is left.

**Turbo.** Watching every generation in real time is slow, so TAB moves evaluation to a
process pool (one worker per CPU core, minus one) that runs whole generations without
drawing. Meanwhile the screen replays the previous generation's top six, and the HUD shows
the generations-per-second rate.

**Rough terrain.** T switches the next generations to bumpy ground built from random
waves. The terrain is seeded by the generation number, so every creature in a generation
faces the same ground. R replays the all-time champion's genome on the terrain it became
champion on.

## Controls

| Key | Action |
|---|---|
| SPACE | pause |
| TAB | watch ↔ turbo |
| 1–5, + / − | speed (×1, ×2, ×4, ×8, unlimited) |
| Y | slow motion (×0.25), to follow single spikes; Y again or 1–5 leaves it |
| T | flat / rough terrain (from the next generation) |
| R | replay the all-time champion |
| click / drag / wheel | select a creature / move the camera / zoom |
| C | camera follows the leader again |
| S | save now |
| H | help |
| F11 | full screen ↔ window |
| ESC | back to the menu (saves automatically) |

## Code tour

In `evrim/`:

| File | What it holds |
|---|---|
| `bodies.py` | the five body plans: limbs, masses, joints, limits, torques |
| `sim.py` | the physics world, sensors, servos, falls, and the tasks that set the score |
| `brain.py` | chip rules, genome layout, mutation and the batched spiking network (numpy) |
| `genetics.py` | the genetic algorithm, families and save files |
| `rules.py` | the fingerprint that ties a save to the rules it evolved under |
| `parallel.py` | turbo mode's process pool |
| `headless.py` | evolution without a window |
| `export.py` | checks the champions in `sampiyonlar/` and exports their motion and brain |
| `app.py` | menu, watch screen, turbo mode, champion replay and keys |
| `chip_tape.py` | recording of every spike and foot contact, and how neurons lock to the stride |
| `chip_raster.py` | the spike stream card and the stride-lock dial |
| `chip_die.py` | the chip card: neurons, wires, counters |
| `hud.py`, `render.py`, `ui.py` | the other cards, drawing and screen scale |

`tests/` checks the chip rules against a plain neuron-by-neuron reference, bit-for-bit replays,
the evolution, the saves, and that the spikes on screen are the ones that were simulated.

## Limits

- A simulation, not hardware: the network follows the chip's number formats and equations,
  but it has not been compiled for or tested on a chip.
- 2D only. For the animals the score is distance minus a small spike price; nothing rewards a natural
  look, so evolution happily keeps odd gaits that work. The humanoid is asked for alternating steps,
  an upright body and little effort, yet its arms still move oddly.
- Every life starts from exactly the same pose, and the humanoid champion depends on it. With an
  extra 0.02-0.30 m/s of speed at the start it stayed up for 15 seconds in only 4 of 15 runs; most
  fell within 3 seconds. From the standard start it is the only one of the six champions that also
  survives 8 other push sequences.
- A step is credited without checking that the other foot carried the body while the feet passed
  each other, so a hop that switches feet can earn step credit too.
- Results vary from run to run; there is no fixed seed in the game (headless runs accept one).
- One simulated step costs roughly twice the CPU time of the old tanh brain (measured
  with the earlier bodies: 1.5 to 2.5 times).
- The interface, creature names and console output are in Turkish.
- Saves made with the old tanh brain (`kayitlar/*.npz`) cannot be opened by this version; it
  leaves those files alone.
- Designed for a 1080p screen.

## Credits

[cleoanka/echospike](https://github.com/cleoanka/echospike) (MIT) served as an example. Ideas
adapted from it: the spike price in the score, an inherited self-adapting mutation step, a
random gain per brain at birth, a low-pass "muscle" trace of the motor spikes, and
left/right mirrored weights. No code was copied.
