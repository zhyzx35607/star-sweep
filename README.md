# StarSweep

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

The native simulation runs at a fixed 60 Hz. It includes 21 virus species, 20 authored bosses with three phases each, 18 support weapons with evolutions, 12 fusions, six sectors, deterministic replays, squad tactics, and roguelike builds. The browser consumes a packed linear-memory view of the same simulation.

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
cargo run --release -p starsweep-sim-cli -- perf-bench
```

This project is released under the MIT License. See [LICENSE](LICENSE).
