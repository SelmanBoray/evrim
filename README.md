# EVRİM: creatures that teach themselves to walk
*[Türkçe](README.tr.md)*

![An evolved humanoid walking 26 metres in 15 seconds](docs/yuruyus.gif)
*Screen recording of the game, cropped to the track: the all-time champion of a humanoid run
(evolved in generation 123) replayed with the R key, from the start line to its 26.3 m
record flag. Nothing in the code describes a step.*

Nobody tells these creatures how to walk. Each one starts with a randomly wired
neural network for a brain and a body made of real physics: capsule limbs with mass,
joint limits and muscles of limited strength. The ones that get furthest in 15 seconds
pass their brains on; the rest disappear. Over tens to a hundred-odd generations,
walking, trotting and crawling show up on their own.

*Evrim* is Turkish for "evolution". Python, a genetic algorithm, a small neural network
and the [pymunk](https://www.pymunk.org/) (Chipmunk2D) physics engine; no machine learning
library and no hand-written gait.

![The watch screen during a kangaroo run](docs/izleme.png)
*The watch screen, generation 35 of a kangaroo run: the whole population runs side by side;
the right panel shows the progress graph, the live brain of the selected creature, the
leaderboard and a chronicle of milestones. (The interface text is in Turkish.)*

## Run it

Python 3.12, on Windows:

```bash
python -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\python -m evrim
```

After installing, `EVRIM.bat` starts it with a double click. On macOS or Linux use
`.venv/bin/python` in the same commands; the dependencies (numpy, pygame-ce, pymunk) are
cross-platform, but the project was developed and tested on Windows.

The game opens full screen at a 1920×1080 logical resolution. Set the environment variable
`EVRIM_PENCERE=1` to start in a 1600×900 window instead; F11 switches at any time.

Pick a body on the menu (left click or keys 1–5 continue a saved run, right click starts
from scratch). Progress is saved to `kayitlar/` after every watched generation, every 10 generations in
turbo mode, and when you return to the menu or quit.

**Without a window**, for measurements:

```bash
.venv\Scripts\python -m evrim.headless insansi 80          # body, number of generations
.venv\Scripts\python -m evrim.headless dortayakli 50 --rough
```

Body keys: `insansi` (humanoid), `raptor`, `dortayakli` (quadruped), `kanguru` (kangaroo),
`tirtil` (caterpillar). It prints best and mean distance, survivors and surviving family
count per generation; it does not write a save file.

## Five bodies

![The menu with five body plans](docs/menu.png)
*The menu. The progress lines on each card come from the author's saved runs.*

| Body | Joints | Brain inputs | Genome size | What we have seen evolve |
|---|---|---|---|---|
| Humanoid | 6 | 22 | 587 | alternating steps on two legs |
| Raptor | 9 | 28 | 770 | running with a horizontal body, tail held up |
| Quadruped | 8 | 28 | 749 | a diagonal-pair trot |
| Kangaroo | 4 | 18 | 465 | using the tail as a fifth limb, like a real kangaroo's slow gait |
| Caterpillar | 5 | 24 | 606 | crawling in waves |

The last column is what showed up in the author's runs, not a guarantee: every run starts
from different random brains and may find a different (sometimes stranger) way to move.

## How it works

**Physics.** Every limb is a capsule (a line segment with a radius) with its own mass, so
what you see on screen is exactly what collides. Joints have angle limits and a torque
limit (the muscle strength, e.g. 220 N·m at a humanoid hip, 8 N·m between caterpillar
segments). The brain runs at 60 Hz, the physics at 180 Hz (3 substeps). Each creature lives
in its own pymunk space, so they never bump into each other and collision checks do not
grow quadratically with population size.

**Brain.** A fully connected network: inputs → 20 hidden neurons (tanh) → one output per
joint (tanh). Inputs are joint angles and angular velocities, six torso values (tilt as
sine and cosine, spin, horizontal and vertical speed, height), ground contact for each
foot, and a sine/cosine clock whose frequency (0.4–3.0 Hz) is itself a gene. Each output is
a target angle: 0 is the starting pose, ±1 are the joint limits. A servo then drives the
joint toward that target within its torque and speed limits.

**Evolution.**

| | |
|---|---|
| Population | 96 |
| Selection | tournament of 3, the fitter of two winners is the main parent |
| Elitism | best 3 copied unchanged |
| Crossover | probability 0.75, uniform over whole neurons (a neuron's incoming weights and bias move together) |
| Mutation | 6 % of genes get Gaussian noise (σ = 0.2); 0.3 % get a big jump (σ = 1.0) |
| Fitness | distance travelled forward in 15 s (torso; middle segment for the caterpillar) |

A creature "falls" when its torso touches the ground or sinks below a height set per body
(this stops bipeds from learning to crawl). A fallen creature freezes and keeps the distance
it had reached. The caterpillar cannot fall.

**Families.** Each of the 96 founders gets a surname and a colour. A child carries the
surname of its fitter parent, with a small colour drift, so the bottom bar shows which
family is taking over the population, sometimes until only one is left.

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
| T | flat / rough terrain (from the next generation) |
| R | replay the all-time champion |
| click / drag / wheel | select a creature / move the camera / zoom |
| C | camera follows the leader again |
| S | save now |
| H | help |
| F11 | full screen ↔ window |
| ESC | back to the menu (saves automatically) |

## Code tour

About 2,300 lines in `evrim/`:

| File | What it holds |
|---|---|
| `bodies.py` | the five body plans: limbs, masses, joints, limits, torques |
| `sim.py` | the physics world, sensors, servos, falls and fitness |
| `brain.py` | genome layout and the batched neural network (numpy) |
| `genetics.py` | the genetic algorithm, families and save files |
| `parallel.py` | turbo mode's process pool |
| `headless.py` | evolution without a window |
| `app.py`, `hud.py`, `render.py`, `ui.py` | menu, watch screen, panels and drawing |

## Limits

- 2D only, and fitness is distance alone: nothing rewards efficiency or a natural look, so
  evolution happily keeps odd gaits that work.
- Results vary from run to run; there is no fixed seed in the game.
- The interface, creature names and console output are in Turkish.
- There are no automated tests. Developed on Windows with a 1080p screen in mind.
