# StarSweep: Deep Space Scavenger · 深空清道夫

> **跨平台太空飞行射击游戏（WeChat MiniProgram + HTML5 Canvas / Web Audio + 多 Crate Rust 仿真工作区）**
> 300 主线关卡 + 无尽模式 · 21 种机制病毒 · 20 种 Boss · 18 种副武器 · 确定性数值平衡模拟器

---

## 一、项目背景与核心定位

**StarSweep（深空清道夫）** 是一款纯前端零后端依赖的纵深太空弹幕清剿游戏。玩家操控悬浮战机自动倾泻主炮与 18 种机制各异的副武器（含招牌无限反弹叠加能量炮 `w1`、激光束、追踪导弹、圣光庇护、蓄力斩等），迎击 21 种具备分裂、吞噬、治疗、吸附、护盾、追踪、孢子等状态机的机制病毒与 20 种四衔级 Boss。

本仓库整合了《深空清道夫》系列的完整双端可玩版本与下一代高性能 Rust 核心工作区：

- **可直玩双端产品层（TypeScript）**：
  - `miniprogram/`：完整保留微信小程序 Skyline / Canvas 2D 工程结构（`project.config.json` 使用标准 `touristappid` 测试占位，零外部云服务依赖）。
  - `web/`：HTML5 Canvas 浏览器直玩适配层（Vite 构建），支持 **鼠标/触屏拖拽 + 键盘 WASD/方向键移动 + Space 暂停**、DPR 高清画布缩放、LocalStorage 3 存档槽与本地高分榜、以及 **Web Audio API 程序化合成音效**（无需外部音频资源即可发声）。
  - `tools/`：60fps 无头战斗模拟器与数值平衡门禁 CLI。
- **v3.0 确定性 Rust 核心工作区（`Cargo.toml` + `crates/`）**：
  - 采用 13 个职责解耦的 Rust Crate（`unsafe_code = "forbid"`，LTO 全局优化）构建定步长 60Hz 确定性数学、空间哈希网格、战斗管线、出怪导演、Boss 演出、肉鸽构筑、战术协同 AI、二进制录像、WASM 绑定与多核仿真 CLI。

---

## 二、系统架构与核心工作流

### 2.1 双端运行态与多 Crate Rust 核心分层架构图

```mermaid
flowchart TB
    subgraph DualTargets["双端交互与宿主表现层"]
        WEB["浏览器直玩端 (web/src/main.ts + HTML5 Canvas + Web Audio 合成音效)"]
        WX["微信小程序端 (miniprogram/pages/index & game + Skyline / Canvas 2D)"]
        SIMTS["TS 无头平衡仿真 CLI (tools/sim.ts & balance.ts & econModel.ts)"]
    end

    subgraph TSEngine["通用 TypeScript 游戏内核 (miniprogram/game/ 36 模块)"]
        WORLD["世界状态与 60fps 主循环 (world.ts / combatFlow.ts / combat.ts)"]
        SPAWN["唯一定锚血量预算编排与种子随机 (levels.ts / spawnScript.ts / spawning.ts / random.ts)"]
        ENTITIES["18 副武器与 21 病毒 / 20 Boss 状态机 (wingmen.ts / weapons.ts / virusBehavior.ts / bossBehavior.ts)"]
        SQUAD["多机 AI 驾驶与协同分工 (autopilot.ts / aiMove.ts / aiCoordination.ts / aiPersonality.ts)"]
        PERSIST["Canvas 渲染管线、图鉴与三槽存档 (render.ts / fx.ts / encyclopedia.ts / save.ts)"]
    end

    subgraph RustWorkspace["v3.0 多 Crate Rust 确定性引擎工作区 (crates/)"]
        RFOUND["基础数学、空间网格与内容表 (starsweep-math / starsweep-grid / starsweep-content)"]
        RDOMAIN["战斗、导演、Boss、肉鸽与经济 (starsweep-combat / director / boss / roguelike / economy)"]
        RSYS["战术协同 AI 与确定性录像 (starsweep-ai / starsweep-replay)"]
        RCORE["60Hz 定步长仿真内核 (starsweep-core)"]
        RBRIDGES["交付出口: WASM 桥接 (starsweep-wasm) & 原生仿真 CLI (starsweep-sim-cli)"]
    end

    WEB --> WORLD
    WX --> WORLD
    SIMTS --> WORLD

    WORLD --> SPAWN
    WORLD --> ENTITIES
    WORLD --> SQUAD
    WORLD --> PERSIST

    RFOUND --> RDOMAIN
    RDOMAIN --> RSYS
    RDOMAIN --> RCORE
    RSYS --> RCORE
    RCORE --> RBRIDGES
    RBRIDGES -.->|"wasm-bindgen 演进接入"| WEB
```

### 2.2 核心机制与工程设计亮点

1. **血量预算唯一派生的关卡编排管线**：
   - 关卡总血量由 `levelHpWith(level)` 全局唯一定锚，自动拆分为 `buildup（铺垫） / press（加压） / breather（喘息） / peak（高潮）` 四段预算配额，同步约束普通怪配额、Boss 编组与峰值威胁上限，确保数值调整平滑无断层。
2. **种子化确定性随机（`SeededRandom`）**：
   - 出怪序列、类型池抽取、分裂角度与 Boss 轮换全部走确定性伪随机流，同一关卡种子下波次结构 100% 可复现，便于定位特定关卡的难度尖峰。
3. **18 种机制副武器与双线成长标定**：
   - 每把副武器具备「火力（伤害）」与「强度（射速/数量/范围/机制阶跃）」双维度成长，围绕 `mainRelCurve` 与档位目标锚点对齐，保留 `w1` 能量炮无限反弹叠加的爽快清屏特性，并支持单人作战、Autopilot 自动巡航及多机 AI 编队协同。
4. **工程化无头仿真与静态平衡闸门**：
   - 所有平衡迭代遵循「无头仿真 -> 平衡闸门校验 -> Vitest 单元测试」闭环，无需打开图形界面即可批量测算 L1–L300 通关耗时分布、胜率与各武器有效 DPS。

---

## 三、基础技术栈与运行环境

- **Web 与小程序端**：TypeScript 5.9、HTML5 Canvas 2D API、Web Audio API（零音频文件依赖程序化音效合成）、微信小程序基础库（Skyline / Canvas 2D，`miniprogram-api-typings`）
- **前端构建与测试工具**：Node.js >= 20（见 `.nvmrc`）、Vite 6、Vitest 3
- **Rust 引擎工作区**：Rust 2021 Edition（`rust-version = "1.85"`，Cargo Workspace Resolver v2，全局禁止 `unsafe_code`，Release 开启 `lto = true` 与 `codegen-units = 1`）

---

## 四、目录结构与关键文件职责

```text
star-sweep-game/
├── Cargo.toml                  # v3.0 Rust Workspace 根清单（管理 13 个引擎与工具 Crate）
├── rust-toolchain.toml         # Rust 工具链版本锁定配置
├── package.json                # Node.js 脚本、Vite 构建与仿真测试入口配置
├── project.config.json         # 微信开发者工具项目配置（appid: touristappid）
├── tsconfig.json               # 主工程 TypeScript 类型检查配置
├── tsconfig.sim.json           # 无头模拟器（.sim/）编译配置
├── vitest.config.ts            # Vitest 单元测试运行配置
├── miniprogram/                # 微信小程序宿主层与通用 TypeScript 战斗内核
│   ├── app.json / app.ts / app.wxss
│   ├── pages/
│   │   ├── index/              # 战机整备首页、21 型病毒四衔级图鉴与存档管理（常驻三 Tab）
│   │   └── game/               # 微信端 Canvas 战斗宿主页面
│   ├── components/navigation-bar/ # 自定义顶部导航栏组件
│   ├── assets/                 # 病毒图鉴图标、TabBar 图标与本地 WAV 音效资源
│   └── game/                   # 36 个核心游戏逻辑模块：
│       ├── world.ts & worldTypes.ts     # 世界状态容器、帧推进主循环与实体生命周期
│       ├── combatFlow.ts & combat.ts    # 弹道步进、空间网格碰撞检测（grid.ts）与伤害结算
│       ├── levels.ts & spawnScript.ts   # 300 关 + 无尽血量预算编排器与四段波次脚本生成
│       ├── spawning.ts & formations.ts  # 顶部安全刷怪队列、进场轨迹（motionPath.ts）与阵型库
│       ├── balanceCurve.ts & config.ts  # 1-2700 级成长曲线基线、经济参数与全局常量
│       ├── weapons.ts & wingmen.ts      # 主炮与 w1-w18 副武器机制实现及里程碑强度曲线
│       ├── virusBehavior.ts & virusAbilities.ts # 21 种机制病毒状态机与分裂/吞噬/护盾/治疗技能
│       ├── bosses.ts & bossBehavior.ts  # 20 种 Boss 属性模板与专属技能调度
│       ├── autopilot.ts & aiMove.ts     # 势场避障自动驾驶、aiCoordination.ts 多机分工与人格
│       ├── render.ts & fx.ts            # Canvas 2D 高帧率渲染器、粒子爆炸与浮动伤害数字
│       ├── encyclopedia.ts & virusDemo.ts # 图鉴数值面板与实时机制演示沙盒
│       └── save.ts & audio.ts           # 三存档槽持久化清洗与音频抽象接口
├── web/                        # HTML5 Canvas 浏览器直玩端（Vite 工程）
│   ├── index.html              # 响应式网页游戏舞台与战机整备 HUD
│   ├── vite.config.ts          # Web 端打包配置（输出至 dist-web/）
│   └── src/
│       ├── main.ts             # 浏览器端主循环桥接、键鼠/触屏控制、Web Audio 合成器与 UI 绑定
│       ├── leaderboard.ts      # 积分结算公式与 LocalStorage 本地高分榜
│       └── style.css           # 太空科幻风格响应式界面样式
├── crates/                     # v3.0 多 Crate Rust 核心工作区（12 运行时 Crate + 1 CLI Crate）
│   ├── starsweep-math/         # 确定性数学、双流 PRNG、向量与几何碰撞原语
│   ├── starsweep-grid/         # 零分配空间哈希网格加速结构
│   ├── starsweep-content/      # 病毒、Boss、副武器、进化、遗物与阵型静态数据定义
│   ├── starsweep-combat/       # 统一伤害管线、元素异常矩阵、弹道与连击过载计算
│   ├── starsweep-director/     # 张力曲线波次导演与预算守恒分配器
│   ├── starsweep-boss/         # 多阶段 Boss 弹幕、激光与弱点部位状态机
│   ├── starsweep-roguelike/    # 局内强化选卡、遗物钩子与跨武器进化融合引擎
│   ├── starsweep-economy/      # 参数化成长曲线、多渠道金币结算与存档模型
│   ├── starsweep-ai/           # 2-10 机分层效用与弹道射线预测战术协同 AI
│   ├── starsweep-replay/       # 确定性输入录像编解码与周期状态哈希校验
│   ├── starsweep-core/         # 60Hz 定步长 SimWorld 核心与渲染快照打包器
│   ├── starsweep-wasm/         # 面向上层 Web 渲染器的 WebAssembly 导出接口层
│   └── starsweep-sim-cli/      # 原生命令行高速无头仿真与平衡校验工具
├── tools/                      # TypeScript 数值模拟与平衡门禁工具集
│   ├── sim.ts                  # 60fps 无头战斗模拟器 CLI
│   ├── balance.ts              # 18 副武器与等级跨度静态平衡闸门
│   ├── econModel.ts            # 通关金币产出与升级购买路径推演模型
│   ├── weaponMapCheck.ts       # 副武器成长单调性与档位形状校验器
│   └── gen_audio.ts            # 合成音效波形生成脚本
├── tests/
│   └── core.test.ts            # Vitest 核心确定性随机、预算守恒、分裂与碰撞回归测试
└── .github/workflows/ci.yml    # GitHub Actions 自动化类型检查、单测、平衡门禁与构建流水线
```

---

## 五、基础启动、构建、使用与测试指南

### 5.1 环境准备

要求 Node.js >= 20（推荐使用 `.nvmrc` 指定版本）；若编译或测试 `crates/` Rust 工作区，需安装 Rust >= 1.85：

```bash
npm install
```

### 5.2 浏览器直接游玩（HTML5 Canvas Web 版）

```bash
# 启动 Vite 本地开发服务器
npm run dev

# 构建生产静态站点（产物输出至 dist-web/）并本地预览
npm run build:web
npm run preview:web
```

- **Web 端操作说明**：支持鼠标按住/触屏拖拽战机，或使用 `W / A / S / D` 及方向键移动，`Space` 暂停/继续；主副武器自动开火，结算后可在整备面板一键升级火力、射速与副武器。

### 5.3 微信小程序端运行

1. 打开 **微信开发者工具**（稳定版）。
2. 选择「导入项目」，目录指向本仓库根目录（含 `project.config.json`）。
3. 使用测试号或保留默认 `touristappid` 编译即可离线畅玩。

### 5.4 TypeScript 数值平衡模拟与单元测试

```bash
# 运行 Vitest 单元测试
npm test

# 执行小程序端与 Web 端全量 TypeScript 类型检查
npm run typecheck
npm run typecheck:web

# 运行 60fps 无头战斗模拟器与静态数值平衡闸门
npm run sim
npm run check:balance
```

### 5.5 Rust 工作区构建、测试与仿真 CLI

```bash
# 运行全部 13 个 Rust Crate 单元测试
cargo test --workspace

# 执行严格 Clippy 静态检查（零警告 + 零 unsafe 门禁）
cargo clippy --workspace --all-targets -- -D warnings

# 运行原生无头仿真 CLI
cargo run -p starsweep-sim-cli --release
```

---

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
