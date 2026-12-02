# StarSweep · 深空清道夫

[![CI](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE) [![Play online](https://img.shields.io/badge/Play-GitHub%20Pages-36cfc9)](https://zhyzx35607.github.io/star-sweep/)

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

## 武器融合

| 组合 | 融合技 |
| --- | --- |
| w1 + w16 | 电弧弹球场 |
| w1 + w7 | 永动棱镜阵 |
| w2 + w9 | 焦熔剧毒爆 |
| w3 + w17 | 光刃十字裁决 |
| w4 + w13 | 饱和打击指挥链 |
| w5 + w6 | 猎杀蜂群网络 |
| w8 + w15 | 神圣锯刃壁垒 |
| w10 + w14 | 引力奇点监狱 |
| w11 + w9 | 熔甲穿透射线 |
| w12 + w16 | 雷爆晶泡链 |
| w14 + w1 | 轨道弹球加速器 |
| w18 + w10 | 时停核冬降临 |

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
cargo run --release -p starsweep-sim-cli -- weapon-matrix
cargo run --release -p starsweep-sim-cli -- econ-audit
cargo run --release -p starsweep-sim-cli -- ai-bench
cargo run --release -p starsweep-sim-cli -- perf-bench
```

浏览器优先使用 WebGL2，环境不支持时自动回退到 Canvas2D。程序化 Web Audio 提供独立主音量、音乐和音效控制、一键静音、四种音乐场景及 54 种音效配置。旧版浏览器存档会复制到 v3 本地存储空间，并保留原始数据。

本项目使用 MIT License，详见 [LICENSE](LICENSE)。
