# EVRİM: simulated creatures that evolve to walk
*[Türkçe](README.tr.md)*

![An evolved human walking across a plain](docs/yuruyus.gif)

A 3D program in which 128 creatures at a time try to walk. Each has a body with weight, joints and muscles of
limited strength, and a small network of spiking neurons for a brain. The first brains are random, and nobody
shows them how to walk: small random changes are tried, the better ones are kept, and walking appears over
hundreds of generations. The human above is one result, recorded from the game and played back at about real speed.

![The first generation falls over; generation 622 walks](docs/nesiller.gif)
*Top: generation 1 of a new run. Bottom: generation 622 of the run that produced the human above. "Ayakta" counts
those still standing. The upper picture freezes once everyone has fallen. Shirt colour is the family.*

*Evrim* is Turkish for "evolution"; the interface is in Turkish.

## Run it

You need [Rust](https://rustup.rs) 1.97.1 or newer and an x86-64 processor with AVX. MuJoCo is included.

```bash
git clone https://github.com/SelmanBoray/evrim.git
cd evrim
cargo run --release
```

The first build downloads and compiles all dependencies, so it takes a while; later starts are quick.

| System | Also needed | Shortcut |
|---|---|---|
| Linux | a C compiler (`gcc`), a Vulkan driver, X11 or XWayland | `./evrim.sh` |
| Windows | the "Desktop development with C++" part of the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/), a current graphics driver, the [Visual C++ 2015-2022 x64 runtime](https://aka.ms/vs/17/release/vc_redist.x64.exe) | `EVRIM.bat` |

**The Windows version has been type-checked but never run.** It was developed and tested on Linux. The shortcuts
start the program if it is already built and build it otherwise; after updating the code, use `cargo run --release`.

Options go after `--`: `cargo run --release -- --pencere` opens a window instead of full screen, `--kalite orta` or
`--kalite dusuk` lowers the picture quality, `--tumlesik` prefers the integrated graphics chip.

Every run starts from new random brains; the evolved human in the pictures is not included. Progress is saved in
`kayitlar/3d/`. If the rules have changed since a save was made, the game sets it aside as `...-eski-1.evrim` and
starts a new run.

## Keys

![The menu with five bodies](docs/menu.jpg)

| Key | Action |
|---|---|
| 1-5 or arrows, Enter | in the menu: choose a body, start or continue |
| Tab | turbo: evolve without drawing the crowd |
| R | watch the champion alone; R again returns to the population |
| D, T | push the champion; put it on rough ground |
| B, P | brain board; hide the panels |
| Space | pause |
| 1-5 | speed ×0.1, ×0.25, ×0.5, ×1, ×2 |
| click, L | select a creature; follow the leader again |
| drag, wheel | turn the camera, zoom |
| Q, F11, H | picture quality, full screen, help |
| Esc | back to the menu; in the menu, quit |

## How it works

![The brain board: spikes, chip and muscles](docs/beyin.jpg)
*The brain board. Left: every spike of the last 1.8 seconds. Middle: the neurons as cells of a chip. Right: the
command to each muscle and the torque it uses. In this champion the 12 interneurons ("Ara") are silent.*

**Body.** [MuJoCo](https://mujoco.org) computes the physics at 240 Hz. The human's proportions, joint ranges and
part of its strength limits come from published measurements; the sources are named in `bodies/insansi.xml`.

**Senses.** Sixty times a second the brain receives trunk tilt, turning, speed and height, the angle of every
muscle-driven joint, and ground contact. These become spikes: a stronger signal means more frequent spikes.

**Brain.** The neurons follow the integer rules of Intel's Loihi 1 research chip: 8-bit weights, 24-bit state, and
only 0/1 spikes between neurons, in steps of 2 ms. A tempo neuron drives a ring of 16 neurons that serves as a
clock for the stride; evolution sets its speed.

**Muscles.** Motor neurons work in groups of six. Their firing rate sets a target angle, and the muscle pulls the
joint there with limited torque. Twisting the trunk and bending it sideways use two opposing groups.

**Evolution.** An evolution strategy without gradients through the brain or physics, and without recorded human
motion. A run starts with 64 random families. Each family tries random changes in opposite pairs and moves towards
those that scored better; weak families are removed. The score rewards forward speed and orderly steps, and
penalises leaning, effort, dragging feet and drifting sideways. So the score does say what a good step is, but not
how to make one. A champion is chosen by a test in conditions not used during evolution.

## What it learned

*All results are kept in this section. The rules are still being tuned, so these numbers will change.*

One evolved human (seed 12, generation 620):

| Test | Result |
|---|---|
| 64 runs of 15 s in unseen conditions | 98 % still upright at the end |
| Speed | 1.14 m/s |
| 180 s with small pushes | 31 of 32 stay up |
| One push of 0.6 m/s | 45 of 64 stay up |
| Steps | 3.3 per second (a person: about 2) |
| Separate runs that found a proper walk | 5 of 6 |

Measured on a laptop with an Intel processor (14 threads used) and an RTX 4070 Laptop graphics card.

| Body | Mass | Muscles | Sensors | Neurons | Genes |
|---|---|---|---|---|---|
| Human | 73 kg | 21 | 72 | 167 | 1819 |
| Raptor | 50 kg | 13 | 52 | 113 | 1105 |
| Quadruped | 32 kg | 17 | 59 | 137 | 1374 |
| Kangaroo | 40 kg | 14 | 58 | 119 | 1266 |
| Caterpillar | 12 kg | 14 | 64 | 155 | 1723 |

No walking results are given for the other four bodies.

## Limits

- Not every run succeeds, and the steps are quicker than a person's.
- Walking is the only skill. Jumping, somersaults, sitting down and standing up do not exist yet.
- The chip is simulated; nothing has run on real neuromorphic hardware. Energy figures are estimates based on values
  attributed to [Davies et al. 2018](https://doi.org/10.1109/MM.2018.112130359) that were not checked against the paper.
- Evolution takes place on flat ground. Rough ground is only for testing a champion.

## Code

| Path | Contents |
|---|---|
| `crates/core` | physics, brain, evolution, saves, and a version without graphics |
| `crates/app` | the 3D program, built with [Bevy](https://bevy.org) |
| `crates/kontrat` | the types shared by the two |
| `bodies` | the five bodies as MuJoCo files |

Evolution without graphics: `cargo run --release -p evrim-core -- evrim --govde insansi --nesil 200 --tohum 1`.
Tests: `cargo test --release -p evrim-core`.

**The earlier 2D version** (Python) is under the tag [`v1-2d`](https://github.com/SelmanBoray/evrim/tree/v1-2d).

## Credits and licences

- [MuJoCo](https://github.com/google-deepmind/mujoco) 4.2.0, Apache-2.0
- [MakeHuman](https://github.com/makehumancommunity/makehuman) mesh, skin, hair and clothes, CC0 1.0
- [Barlow](https://github.com/jpt/barlow) fonts, SIL Open Font License 1.1
- [cleoanka/echospike](https://github.com/cleoanka/echospike) (MIT) inspired the 2D version and through it this one; no code was copied
- Neuron rules: Intel's Loihi 1 as described by Davies et al., with the update order from Lava and Brian2Loihi

Details and licence texts: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). For the project's own code, `Cargo.toml`
names the MIT licence; a licence file has not been added yet.
