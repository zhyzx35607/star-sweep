# StarSweep · 深空清道夫

StarSweep 是一款确定性深空动作游戏，使用 12 个 Rust Crate 构建模拟核心，并通过 WebAssembly 在浏览器运行。

**在线游玩：** https://zhyzx35607.github.io/star-sweep/

## 架构

```text
starsweep-math ─ starsweep-grid ─ starsweep-content
                         │
starsweep-combat ─ starsweep-director ─ starsweep-boss
                         │
starsweep-roguelike ─ starsweep-economy ─ starsweep-ai
                         │
starsweep-core ─ starsweep-replay ─ starsweep-wasm ─ WebGL2 客户端
```

原生模拟以固定 60 Hz 运行，包含 21 种病毒、20 位各具三阶段机制的 Boss、18 把副武器及进化、12 种融合、六大星区、确定性录像、小队战术与肉鸽构筑。浏览器从同一模拟读取紧凑线性内存快照。

## 本地运行

需要 Rust stable、`wasm32-unknown-unknown`、`wasm-pack` 和 Node.js 20 以上版本。

```sh
npm ci
wasm-pack build crates/starsweep-wasm --target web --release --out-dir ../../web/public/wasm-pkg
npm run dev
```

运行验证和原生仿真工具：

```sh
npm run typecheck
npm test
npm run build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run --release -p starsweep-sim-cli -- balance-gate
cargo run --release -p starsweep-sim-cli -- perf-bench
```

本项目使用 MIT License，详见 [LICENSE](LICENSE)。
