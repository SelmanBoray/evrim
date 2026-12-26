# Third-party notices

Files from other projects that are stored in this repository and built into the program:

| Component | Files | Licence | Full text |
|---|---|---|---|
| MuJoCo 4.2.0, Google DeepMind | `crates/core/mujoco/libmujoco.so.gz`, `mujoco.dll.gz` (unmodified release libraries, compressed) | Apache-2.0 | [LICENSE](crates/core/mujoco/LICENSE) |
| Libraries inside MuJoCo | the same two files | various | [THIRD_PARTY_NOTICES](crates/core/mujoco/THIRD_PARTY_NOTICES) |
| Barlow, Barlow Condensed and Semi Condensed | `crates/app/assets/Barlow*.ttf` | SIL Open Font License 1.1 | [Barlow-OFL.txt](crates/app/assets/Barlow-OFL.txt) |
| MakeHuman base mesh, shapes, skin, hair, clothes | `crates/app/assets/insan/insan.bin`, `insan.ktx2` (derived from the originals) | CC0 1.0 | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/legalcode); sources in [KAYNAK.txt](crates/app/assets/insan/KAYNAK.txt) |

Anyone passing on a built program should include this file and the texts linked above. The Rust libraries listed in
`Cargo.lock` are not stored here; `cargo` downloads them during the build, and their own licences also apply to a
built program.

Ideas and rules, with no code or files copied:

- [cleoanka/echospike](https://github.com/cleoanka/echospike) (MIT): inspiration for the 2D version of this project.
- Loihi 1, Intel: neuron equations and number formats, after M. Davies et al., "Loihi: A Neuromorphic Manycore
  Processor with On-Chip Learning", IEEE Micro 38(1), 2018, [doi 10.1109/MM.2018.112130359](https://doi.org/10.1109/MM.2018.112130359).
  The update order follows Lava and Brian2Loihi. This project is not connected with Intel.
