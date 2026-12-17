# Third-party notices

QuickT itself is licensed under the MIT License (see [LICENSE](LICENSE)).
The following components are included in, or used by, QuickT.

## Bundled assets

| Component | Where | License / attribution |
|---|---|---|
| Adwaita Sans | `assets/fonts/AdwaitaSans-*.ttf` | Static regular and semibold instances from Adwaita Sans. SIL Open Font License 1.1, see `assets/fonts/AdwaitaSans-OFL.txt`. |
| Space Grotesk | `assets/fonts/SpaceGrotesk-*.ttf` | SIL Open Font License 1.1; see `assets/fonts/SpaceGrotesk-OFL.txt`. Copyright 2020 The Space Grotesk Project Authors. |
| JetBrains Mono | `assets/fonts/JetBrainsMono-*.ttf` | SIL Open Font License 1.1; see `assets/fonts/JetBrainsMono-OFL.txt`. Copyright 2020 The JetBrains Mono Project Authors. |
| potion-base-8M | `assets/model/*` | Model2Vec static embedding model by Minish Lab, MIT; model card in `assets/model/MODEL-README.md`. |
| Wikipedia extracts | `assets/kb/seed-refs.json` | Wikipedia text is available under CC BY-SA 4.0. Each bundled extract keeps its article title and source attribution; see <https://www.wikipedia.org/> and <https://creativecommons.org/licenses/by-sa/4.0/>. |
| Field Notebook | seed vocabulary and prompt templates in `assets/kb/seed.txt` | Source material for the bundled seed entries, with page citations (`N1`–`N9`). Written by the QuickT author and released under QuickT's MIT license. |

## Rust dependencies

QuickT builds from the versions pinned in `Cargo.lock`. The direct dependencies and
their declared licenses are:

| Crate | License |
|---|---|
| eframe / egui (0.38) | MIT OR Apache-2.0 |
| winit (0.30) | Apache-2.0 |
| image (0.25) | MIT OR Apache-2.0 |
| arboard (3.7) | MIT OR Apache-2.0 |
| tiny-skia (0.11) | BSD-3-Clause |
| ab_glyph (0.2) | Apache-2.0 |
| serde / serde_json | MIT OR Apache-2.0 |
| toml (1.2) | MIT OR Apache-2.0 |
| model2vec-rs (0.6) | MIT |

Their transitive dependencies keep their own licenses; `cargo metadata` and the
license files in the Cargo registry list them. The full text of the MIT and
Apache-2.0 licenses is available from <https://opensource.org/licenses/MIT> and
<https://www.apache.org/licenses/LICENSE-2.0>.
