# EVRİM: creatures that teach themselves to walk
*[Türkçe](README.tr.md)*

![An evolved quadruped running while its spikes stream past](docs/yuruyus.gif)
*Recorded from the game in real time: a quadruped champion with a spiking brain (generation 40,
52.0 m in 15 seconds). The strip at the bottom shows every spike of its brain as it happens, from
the senses (top) to the motor neurons; on the right the same brain is drawn as a chip whose
cells light up as they fire.*

Nobody tells these creatures how to walk. Each one starts with a randomly wired **spiking
neural network** for a brain and a body made of real physics: capsule limbs with mass,
joint limits and muscles of limited strength. The brain follows the rules of Intel's Loihi 1
neuromorphic chip: integer neurons, 8-bit weights, and nothing but 0/1 spikes between
neurons. **It is a simulation; it has never been run on real neuromorphic hardware.** The
creatures get 15 seconds each. Parents are chosen by score, the distance covered minus a small
price for spiking; brains that are not chosen disappear. Over some tens of generations, ways of
walking and crawling show up on their own.

*Evrim* is Turkish for "evolution". Python, a genetic algorithm, a chip simulation written
in numpy and the [pymunk](https://www.pymunk.org/) (Chipmunk2D) physics engine; no machine
learning library, no gradients and no hand-written gait.

![The watch screen during a raptor run](docs/izleme.png)
*The watch screen, generation 41 of a raptor run (record so far 35.5 m): the whole population
runs side by side. Below are the live spikes and foot contacts of the leader, or of the creature
you click; on the right the progress graph, its brain as a chip, the leaderboard and a chronicle
of milestones. (The interface text is in Turkish.)*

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

A champion repeats its record only under the rules it evolved with. Each save therefore carries
a fingerprint computed from the brain, physics and body rules. If the rules have changed, the
game does not continue that save: it renames it to `<body>-eski-1.npz` ("eski" means old), says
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

**Tests:** `.venv\Scripts\python -m unittest`

## Five bodies

![The menu with five body plans](docs/menu.png)
*The menu with five of the 40-generation runs measured below: each card shows the generation that
comes next and the run's record. The mouse is over the quadruped, so its champion is walking and
its spikes run along the bottom.*

| Body | Joints | Spike inputs | Neurons | Genome size |
|---|---|---|---|---|
| Humanoid | 6 | 36 | 35 | 609 |
| Raptor | 9 | 48 | 38 | 848 |
| Quadruped | 8 | 46 | 37 | 779 |
| Kangaroo | 4 | 28 | 33 | 941 |
| Caterpillar | 5 | 36 | 34 | 1142 |

The kangaroo and the caterpillar have no left and right side, so their brains cannot be
mirrored and their genomes are longer. Every run starts from different random brains and may
find a different (sometimes stranger) way to move.

**Measured results.** 40 generations per body, six seeds (three for the humanoid), flat
ground; the longest distance reached per run, as mean and standard deviation over seeds, in
metres. "Tanh" is the project's old non-spiking brain, measured with the same bodies, seeds
and number of generations.

| Body | Spiking, best | Tanh, best | Spiking, gen. mean | Tanh, gen. mean | Firing | Energy estimate |
|---|---|---|---|---|---|---|
| Humanoid | 11.7 ± 4.8 | **20.6** ± 2.0 | 1.9 | 5.2 | 15.7 Hz | 1.7 µW |
| Raptor | **33.4** ± 13.1 | 22.9 ± 3.0 | 15.5 | 4.6 | 20.2 Hz | 2.1 µW |
| Quadruped | **47.0** ± 5.0 | 30.3 ± 6.8 | 31.3 | 10.0 | 18.7 Hz | 2.0 µW |
| Kangaroo | 29.1 ± 6.0 | **35.7** ± 8.7 | 12.0 | 8.2 | 11.7 Hz | 1.6 µW |
| Caterpillar | 12.8 ± 4.8 | 11.3 ± 2.4 | 9.5 | 7.2 | 13.9 Hz | 1.8 µW |

The generation mean covers all 96 creatures of generation 40; firing (mean of hidden and
motor neurons) and energy are those of the champions. The quadruped's gain is clear. The
raptor's mean is higher but its seeds scatter widely (19-49 m), and the differences for the
kangaroo and the caterpillar are not settled by this many seeds. The humanoid is clearly
worse with the spiking brain: after 40 generations none of its three champions stays up for the
full 15 seconds; each covers some metres and falls.

The comparison does not isolate "spikes versus tanh": the spiking brain also brings a
mirrored genome, sparse wiring and adaptive mutation. With an earlier tuning of the spiking
brain (25 generations, three seeds), switching the mirroring off took the quadruped from 41.8 m
to 28.6 m and the raptor from 19.9 m to 17.5 m.

Controls: with the sensory spikes cut, champions with legs average only 0.2-6 m and the
caterpillar stays where it is; with the tempo neuron silenced, raptor and kangaroo average
about 1 m, quadruped and caterpillar about 5 m. The humanoid is the exception: one of its three
champions went further without the tempo neuron. So the senses are really in use in every body,
and the on-chip rhythm in all but the humanoid.

## How it works

**Physics.** Every limb is a capsule (a line segment with a radius) with its own mass, so
what you see on screen is exactly what collides. Joints have angle limits and a torque
limit (the muscle strength, e.g. 220 N·m at a humanoid hip, 8 N·m between caterpillar
segments). The brain runs at 60 Hz, the physics at 180 Hz (3 substeps). Each creature lives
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

**Evolution.** The genes are the chip's own integers: weights and biases.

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
record belongs to whoever went furthest; a slightly shorter but quieter run can still be the
better parent.

A creature "falls" when its torso touches the ground or sinks below a height set per body
(this stops bipeds from learning to crawl). A fallen creature freezes and keeps the distance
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
faces the same ground. R replays the all-time champion's genome on the terrain it set its
record on.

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
| `sim.py` | the physics world, sensors, servos, falls and fitness |
| `brain.py` | chip rules, genome layout, mutation and the batched spiking network (numpy) |
| `genetics.py` | the genetic algorithm, families and save files |
| `rules.py` | the fingerprint that ties a save to the rules it evolved under |
| `parallel.py` | turbo mode's process pool |
| `headless.py` | evolution without a window |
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
- 2D only; the score is distance minus a small spike price. Nothing rewards a natural look,
  so evolution happily keeps odd gaits that work.
- Results vary from run to run; there is no fixed seed in the game (headless runs accept one).
- One simulated step costs roughly twice the CPU time of the old tanh brain (measured: 1.5 to
  2.5 times, depending on the body).
- The interface, creature names and console output are in Turkish.
- Saves made with the old tanh brain (`kayitlar/*.npz`) cannot be opened by this version; it
  leaves those files alone.
- Designed for a 1080p screen.

## Credits

[cleoanka/echospike](https://github.com/cleoanka/echospike) (MIT) served as an example. Ideas
adapted from it: the spike price in the score, an inherited self-adapting mutation step, a
random gain per brain at birth, a low-pass "muscle" trace of the motor spikes, and
left/right mirrored weights. No code was copied.
