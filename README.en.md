# StarSweep

[简体中文](README.md) · English

[![CI](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE) [![Play online](https://img.shields.io/badge/Play-GitHub%20Pages-36cfc9)](https://zhyzx35607.github.io/star-sweep/)

StarSweep is a deterministic deep-space action game built on a 12-crate Rust simulation and a WebAssembly browser client.

**Play:** https://zhyzx35607.github.io/star-sweep/

## Quick start

Choose **开始玩** (Play) for the solo arcade mode. Drag or use the arrow keys / WASD to steer; the main cannon targets automatically. The combat display shows the wave, remaining enemies, health, shield, credits, weapon levels, overdrive, combo, and score. Waves advance automatically, with an upgrade choice between cleared waves.

Open **机库升级** (Hangar upgrades) to inspect weapons and their unlock requirements. Locked equipment shows the required level or credit cost before it can be equipped. The main screen supports playing without opening the advanced tools.

## Architecture

```text
starsweep-math ─ starsweep-grid ─ starsweep-content
                         │
starsweep-combat ─ starsweep-director ─ starsweep-boss
                         │
starsweep-roguelike ─ starsweep-economy ─ starsweep-ai
                         │
starsweep-core ─ starsweep-replay ─ starsweep-wasm ─ WebGL2 client
starsweep-sim-cli ─ native campaign / weapon / economy simulation and performance benchmarks
```

The native simulation runs at a fixed 60 Hz. Its catalogs define 21 virus species, 20 authored bosses with three phases each, 18 support weapons and evolutions, 12 weapon fusions, six sectors, deterministic replays, squad tactics, and roguelike builds. The browser reads a packed linear-memory view of the Rust simulation.

### Rust crate responsibilities

The runtime consists of these 12 crates. A separate native CLI supports development and CI verification:

| Crate | Responsibility |
| --- | --- |
| `starsweep-math` | Deterministic vectors, geometry, and random-number foundations. |
| `starsweep-grid` | Entity spatial indexing and neighborhood queries. |
| `starsweep-content` | Static definitions for viruses, weapons, relics, and levels. |
| `starsweep-combat` | Primary and support weapons, damage, elemental reactions, graze, and combo rules. |
| `starsweep-director` | Campaign waves, spawn budgets, and enemy formation scheduling. |
| `starsweep-boss` | Boss phases, attack scripts, hazard zones, and breakable components. |
| `starsweep-roguelike` | Relics, in-run upgrade choices, and their effects. |
| `starsweep-economy` | Currency, upgrade pricing, unlocks, and prestige economy. |
| `starsweep-ai` | Wingmate tactical decisions, target assignment, and coordinated evasion. |
| `starsweep-replay` | Deterministic input recordings, state hashes, and multiplayer protocol data. |
| `starsweep-core` | Fixed-step ECS simulation, entity state, and the unified game loop. |
| `starsweep-wasm` | Browser exports for the simulation API and compact render snapshots. |

`starsweep-sim-cli` is the 13th workspace crate and is not part of the browser runtime. It runs native campaign, weapon, and economy simulations in parallel and provides performance benchmarks.

## Support weapon roster

| ID | Weapon | Tactical role | Element | Unlock |
| --- | --- | --- | --- | ---: |
| w1 | Ricochet Cannon | Ricochet | Radiant | L1 |
| w2 | Corona Flame | Area | Thermal | L1 |
| w3 | Orbital Laser | Precision | Radiant | L10 |
| w4 | Homing Missile | Precision | Thermal | L20 |
| w5 | Orbit Drones | Escort | Radiant | L30 |
| w6 | Vanguard Skirmisher | Support | Volt | L40 |
| w7 | Twin Boost Line | Support | Radiant | L50 |
| w8 | Orbiting Saw | Area | Thermal | L60 |
| w9 | Corrosive Mortar | Area | Corrosive | L70 |
| w10 | Time Dilation Dome | Control | Cryo | L80 |
| w11 | Inferno Tower | Precision | Thermal | L100 |
| w12 | Cryo-G Graviton Bubbles | Control | Cryo / Gravity | L120 |
| w13 | Sky Hive Swarm | Area | Volt | L130 |
| w14 | Black Hole Generator | Control | Gravity | L140 |
| w15 | Seraphic Ward | Support | Radiant | L150 |
| w16 | Chain Lightning | Chain | Volt | L160 |
| w17 | Celestial Blade | Blade | Radiant / Thermal | L170 |
| w18 | Thermonuclear Strike | Ultimate | Radiant / Thermal | L180 |

## Boss encounters

Every authored Boss has three escalating phases, telegraphed attacks, and breakable components. These signatures summarize each encounter script.

| Boss | Title | First encounter | Signature mechanics |
| --- | --- | ---: | --- |
| APEX-01 | Swiftwind | L5 | Dash attacks with aimed fans and delayed bursts |
| TITAN-02 | Quake Colossus | L10 | Bouncing charges, gravity arcs, and summoned support |
| CHRONO-03 | Chrono Mire | L15 | Phase shifts, delayed mines, and black-hole pulls |
| BROOD-04 | Neon Broodmother | L20 | Summoned hatchlings with homing volleys and minefields |
| CYCLONE-05 | Cyclone Twinblades | L25 | Sweeping lasers, refracting walls, and dash attacks |
| MIASMA-06 | Miasma Mycarch | L30 | Safe corridors and breakable nodes that reduce hazards |
| CRIMSON-07 | Crimson Bloodlord | L35 | Homing volleys with summon and healing phases |
| FURY-08 | Fury Lion | L40 | Repeated charges and dashes through warned corridors |
| NOVA-09 | Nova Star | L45 | Phase shifts, delayed minefields, and breakable hazards |
| LANCE-10 | Warp Lancer | L50 | Fast charges and dashes paired with sweeping lasers |
| PULSAR-11 | Magnetar Pulsar | L55 | Periodic polarity fields with spiral and mine patterns |
| PRISM-12 | Prism Sovereign | L60 | Refracting walls, laser cages, and phase shifts |
| GLACIER-13 | Glacier Queen | L65 | Phase shifts with wave curtains and delayed minefields |
| HUNTER-14 | All-Seeing Hunter | L70 | Sweeping lasers, homing volleys, and summoned support |
| AEGIS-15 | Aegis Citadel | L75 | Breakable defensive network with phase-shifted attacks |
| WRAITH-16 | Quantum Wraith | L80 | Phase shifts, refracting walls, and delayed mines |
| MAW-17 | Void Maw | L85 | Black-hole pulls and devouring growth with summons |
| SERAPH-18 | Nano Seraph | L90 | Healing phases with ring barrages and safe corridors |
| HYDRA-19 | Fission Hydra | L95 | Breakable network with spirals and delayed bursts |
| NEXUS-20 | Warp Nexus | L100 | Phase shifts, summons, and breakable nodes amid laser cages |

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

The browser uses a WebGL2 renderer when available and falls back to Canvas2D. Its procedural Web Audio engine has independent master, music, and effects levels, a mute control, four music scenes, and 56 authored sound profiles. Legacy browser saves are copied to the v3 local-storage namespace while their original data remains intact.

This project is released under the MIT License. See [LICENSE](LICENSE).
