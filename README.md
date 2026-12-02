# StarSweep

[![CI](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE) [![Play online](https://img.shields.io/badge/Play-GitHub%20Pages-36cfc9)](https://zhyzx35607.github.io/star-sweep/)

StarSweep is a deterministic deep-space action game built on a 12-crate Rust simulation and a WebAssembly browser client.

**Play:** https://zhyzx35607.github.io/star-sweep/

## Architecture

```text
starsweep-math ─ starsweep-grid ─ starsweep-content
                         │
starsweep-combat ─ starsweep-director ─ starsweep-boss
                         │
starsweep-roguelike ─ starsweep-economy ─ starsweep-ai
                         │
starsweep-core ─ starsweep-replay ─ starsweep-wasm ─ WebGL2 client
```

The native simulation runs at a fixed 60 Hz. Its catalogs define 21 virus species, 20 authored bosses with three phases each, 18 support weapons and evolutions, 12 weapon fusions, six sectors, deterministic replays, squad tactics, and roguelike builds. The browser reads a packed linear-memory view of the Rust simulation.

## Weapon fusions

| Pair | Fusion |
| --- | --- |
| w1 + w16 | Arc Ball Lightning Field |
| w1 + w7 | Eternal Prism Array |
| w2 + w9 | Volatile Melt |
| w3 + w17 | Cross-Blade Verdict |
| w4 + w13 | Saturation Strike Command |
| w5 + w6 | Hunter Mark Network |
| w8 + w15 | Holy Saw Bastion |
| w10 + w14 | Gravitational Prison |
| w11 + w9 | Melt Armor Ray |
| w12 + w16 | Thunder Crystal Chain |
| w14 + w1 | Orbital Marble Slingshot |
| w18 + w10 | Nuclear Winter |

## Run locally

Requirements are Rust stable with `wasm32-unknown-unknown`, `wasm-pack`, and Node.js 20 or newer.

```sh
npm ci
wasm-pack build crates/starsweep-wasm --target web --release --out-dir ../../web/public/wasm-pkg
npm run dev
```

Run validation and native simulation tools with:

```sh
npm run typecheck
npm test
npm run build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run --release -p starsweep-sim-cli -- balance-gate
cargo run --release -p starsweep-sim-cli -- weapon-matrix
cargo run --release -p starsweep-sim-cli -- econ-audit
cargo run --release -p starsweep-sim-cli -- ai-bench
cargo run --release -p starsweep-sim-cli -- perf-bench
```

The browser uses a WebGL2 renderer when available and falls back to Canvas2D. Its procedural Web Audio engine has independent master, music, and effects levels, a mute control, four music scenes, and 54 authored sound profiles. Legacy browser saves are copied to the v3 local-storage namespace while their original data remains intact.

This project is released under the MIT License. See [LICENSE](LICENSE).
