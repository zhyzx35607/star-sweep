# StarSweep · 深空清道夫

[简体中文](README.zh-CN.md) · [English](#english)

[![CI](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/zhyzx35607/star-sweep/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE) [![Play online](https://img.shields.io/badge/Play-GitHub%20Pages-36cfc9)](https://zhyzx35607.github.io/star-sweep/)

StarSweep 是一款确定性深空动作游戏，使用 12 个 Rust Crate 构建模拟核心，并通过 WebAssembly 在浏览器运行。

**在线游玩：** https://zhyzx35607.github.io/star-sweep/

## 快速开始

打开在线页面后选择「开始玩」即可进入单舰街机模式。鼠标或触摸拖动控制主舰，键盘方向键（或 WASD）移动；主炮会自动锁定并射击，副武器按冷却自动释放。战场 HUD 会显示当前关卡与波次、剩余敌人、生命/护盾、金币、武器等级、暴走充能、连击和分数。清空波次后会自动进入下一波并提供升级选择，击败 Boss 即完成关卡。

「机库升级」用于查看已解锁武器和升级条件。锁定项目会直接显示解锁所需的关卡或金币，未满足条件时无法装备；无需配置开发工具即可开始游戏。浏览器不支持 WebGL2 时会自动使用 Canvas2D 渲染。

## 架构

```text
starsweep-math ─ starsweep-grid ─ starsweep-content
                         │
starsweep-combat ─ starsweep-director ─ starsweep-boss
                         │
starsweep-roguelike ─ starsweep-economy ─ starsweep-ai
                         │
starsweep-core ─ starsweep-replay ─ starsweep-wasm ─ WebGL2 客户端
starsweep-sim-cli ─ 原生战役 / 武器 / 经济仿真与性能基准
```

原生模拟以固定 60 Hz 运行，包含 21 种病毒、20 位各具三阶段机制的 Boss、18 把副武器及进化、12 种融合、六大星区、确定性录像、小队战术与肉鸽构筑。浏览器从同一模拟读取紧凑线性内存快照。

### Rust Crate 职责

游戏运行时由以下 12 个 Crate 组成；另有一个仅用于开发与 CI 验证的原生 CLI 工具：

| Crate | 职责 |
| --- | --- |
| `starsweep-math` | 确定性向量、几何与随机数基础。 |
| `starsweep-grid` | 实体空间索引与邻域查询。 |
| `starsweep-content` | 病毒、武器、遗物与关卡等静态内容定义。 |
| `starsweep-combat` | 主副武器、伤害、元素反应、擦弹与连击规则。 |
| `starsweep-director` | 战役波次、刷怪预算与敌人编队调度。 |
| `starsweep-boss` | Boss 阶段、攻击剧本、危险区与部位机制。 |
| `starsweep-roguelike` | 遗物和局内强化选择及其效果。 |
| `starsweep-economy` | 货币、升级价格、解锁和声望经济。 |
| `starsweep-ai` | 僚机战术决策、目标分配与协同规避。 |
| `starsweep-replay` | 确定性输入录像、状态哈希与联机协议数据。 |
| `starsweep-core` | 固定步长 ECS 仿真、实体状态与统一游戏循环。 |
| `starsweep-wasm` | 将模拟接口和紧凑渲染快照导出给浏览器。 |

`starsweep-sim-cli` 是第 13 个 workspace crate，但不属于浏览器运行时；它在原生环境并行运行战役、武器与经济仿真，并提供性能基准。

## 副武器目录

| ID | 武器 | 战术定位 | 元素 | 解锁关卡 |
| --- | --- | --- | --- | ---: |
| w1 | 能量弹珠炮 | 弹射 | 辐射 | L1 |
| w2 | 日冕喷焰器 | 范围 | 热能 | L1 |
| w3 | 轨道激光炮 | 精准 | 辐射 | L10 |
| w4 | 追踪导弹 | 精准 | 热能 | L20 |
| w5 | 星环浮游炮 | 护航 | 辐射 | L30 |
| w6 | 先锋狙击机 | 支援 | 雷电 | L40 |
| w7 | 双联增幅线 | 支援 | 辐射 | L50 |
| w8 | 电锯切割器 | 范围 | 热能 | L60 |
| w9 | 酸液喷射器 | 范围 | 腐蚀 | L70 |
| w10 | 时间缓滞场 | 控制 | 极寒 | L80 |
| w11 | 地狱塔 | 精准 | 热能 | L100 |
| w12 | 引力晶泡机 | 控制 | 极寒 / 引力 | L120 |
| w13 | 蜂群导弹 | 范围 | 雷电 | L130 |
| w14 | 黑洞发生器 | 控制 | 引力 | L140 |
| w15 | 圣光庇护 | 支援 | 辐射 | L150 |
| w16 | 连锁闪电 | 连锁 | 雷电 | L160 |
| w17 | 激光利刃 | 刃击 | 辐射 / 热能 | L170 |
| w18 | 核弹发射器 | 终极 | 辐射 / 热能 | L180 |

## Boss 战役

每位 Boss 都有三阶段递进机制、明确预警的攻击与可破坏部件。下表概述各自的演出特色。

| Boss | 名称 | 首次登场 | 标志机制 |
| --- | --- | ---: | --- |
| APEX-01 | 疾风迅影 | L5 | 冲刺攻击、追踪扇形弹幕与延迟爆发 |
| TITAN-02 | 震荡巨像 | L10 | 反弹冲锋、引力弹幕与召唤支援 |
| CHRONO-03 | 泥沼时钟 | L15 | 相位转移、延迟雷区与黑洞牵引 |
| BROOD-04 | 霓虹母巢 | L20 | 召唤幼体、追踪弹幕与布雷 |
| CYCLONE-05 | 飓风双镰 | L25 | 扫掠激光、折射墙与冲刺攻击 |
| MIASMA-06 | 瘴气菌皇 | L30 | 安全通道与可破坏的减危节点 |
| CRIMSON-07 | 猩红血皇 | L35 | 追踪弹幕、召唤与恢复阶段 |
| FURY-08 | 熔核狂狮 | L40 | 穿越预警通道的连续冲锋与突进 |
| NOVA-09 | 殉爆恒星 | L45 | 相位转移、延迟雷区与可破坏危险节点 |
| LANCE-10 | 折跃枪骑 | L50 | 高速冲锋、突进与扫射激光 |
| PULSAR-11 | 磁暴脉冲星 | L55 | 周期性极性场、螺旋弹幕与雷区 |
| PRISM-12 | 棱镜光尊 | L60 | 折射弹幕墙、激光牢笼与相位转移 |
| GLACIER-13 | 极寒霜后 | L65 | 相位转移、波幕弹幕与延迟雷区 |
| HUNTER-14 | 天眼猎杀者 | L70 | 扫掠激光、追踪弹幕与召唤支援 |
| AEGIS-15 | 圣盾堡垒 | L75 | 可破坏防御网络与相位变化攻击 |
| WRAITH-16 | 量子魅影 | L80 | 相位转移、折射弹幕墙与延迟雷区 |
| MAW-17 | 虚空巨噬 | L85 | 黑洞牵引、吞噬成长与召唤 |
| SERAPH-18 | 纳米圣愈 | L90 | 恢复阶段、环形弹幕与安全通道 |
| HYDRA-19 | 裂变九头蛇 | L95 | 可破坏网络、螺旋弹幕与延迟爆发 |
| NEXUS-20 | 折跃枢纽 | L100 | 激光牢笼中的相位转移、召唤与可破坏节点 |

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

浏览器优先使用 WebGL2，环境不支持时自动回退到 Canvas2D。程序化 Web Audio 提供独立主音量、音乐和音效控制、一键静音、四种音乐场景及 56 种音效配置。旧版浏览器存档会复制到 v3 本地存储空间，并保留原始数据。

本项目使用 MIT License，详见 [LICENSE](LICENSE)。

## English

StarSweep is a deterministic deep-space arcade game built around a Rust simulation and WebAssembly, with WebGL2 rendering and a Canvas2D fallback. The Chinese interface is the primary player experience; this section provides an English project and setup guide.

**Play online:** [zhyzx35607.github.io/star-sweep](https://zhyzx35607.github.io/star-sweep/)

Choose **开始玩** (Play) for the solo arcade mode. Drag or use the arrow keys / WASD to steer; the main cannon targets automatically. The combat display shows the wave, remaining enemies, health, shield, credits, weapon levels, overdrive, combo, and score. Waves advance automatically, with an upgrade choice between cleared waves.

### Build and test locally

Requirements: stable Rust, the `wasm32-unknown-unknown` target, `wasm-pack`, and Node.js 20 or newer.

```sh
npm ci
wasm-pack build crates/starsweep-wasm --target web --release --out-dir ../../web/public/wasm-pkg
npm run dev
```

Useful checks include `npm run typecheck`, `npm test`, `npm run build`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets -- -D warnings`. Native simulation gates are available through `cargo run --release -p starsweep-sim-cli -- balance-gate` and `perf-bench`.

The workspace contains 12 runtime Rust crates plus the native `starsweep-sim-cli`. It includes 21 virus species, 20 multi-phase bosses, 18 support weapons and evolutions, 12 weapon fusions, six elemental types, deterministic replays, squad AI, and browser-based reference and balance tools. See [README.zh-CN.md](README.zh-CN.md) for the complete Chinese weapon, boss, and architecture catalogs. Licensed under MIT; see [LICENSE](LICENSE).
