# StarSweep: Deep Space Scavenger · 深空清道夫

> **双端飞行射击游戏（WeChat MiniProgram + HTML5 Canvas Web Playable）**
> 300 主线关卡 + 无尽模式 · 21 种机制病毒 · 20 种 Boss · 18 种副武器 · 确定性数值平衡模拟器

---

## ✨ 核心特性

- **双端运行（WeChat + Web 零依赖直玩）**：
  - `miniprogram/`：完整保留微信小程序 Skyline / Canvas 2D 工程结构（`project.config.json` 使用标准 `touristappid` 测试占位）。
  - `web/`：全新 HTML5 Canvas 浏览器直玩适配层（Vite 构建），支持 **鼠标/触屏拖拽 + 键盘 WASD/方向键移动 + Space 暂停**、DPR 自适应画布、LocalStorage 3 存档槽与本地高分榜、以及 **Web Audio API 程序化合成音效**（无需任何外部音频文件）。
- **关卡血量预算编排管线**：
  - 关卡总血量由 `levelHpWith(level)` 唯一派生，自动拆分 `buildup / press / breather / peak` 四段配额与波次结构，结合 `SeededRandom` 保证同种子编排 100% 可复现。
- **18 种机制副武器 & 21 种机制病毒**：
  - 共享双线成长（伤害线 / 强度线），全库输出围绕 `mainRelCurve` 与 `WING_TIER_TARGET` 静态锚点标定。
  - 支持单人作战、AI 自动驾驶（Autopilot）与多机 AI 协同编队。
- **工程化仿真与自动化测试**：
  - `npm run sim`：无头 60fps 战斗模拟器 CLI，输出胜率、中位/P95 时长、Boss 有效 DPS 与 AI 协同指标。
  - `npm run check:balance`：静态数值闸门校验（18 把武器 1..2700 级曲线形状与档位锚）。
  - `npm test`：基于 Vitest 的核心数值、随机确定性、分裂与碰撞管线单元测试。

---

## 🚀 快速开始

### 1. 环境准备

要求 Node.js >= 20（推荐使用 `.nvmrc` 指定版本）：

```bash
npm install
```

### 2. 浏览器直接游玩（HTML5 Canvas Web 版）

```bash
# 启动开发服务器（默认 http://localhost:5178）
npm run dev

# 构建生产静态包（输出至 dist-web/）
npm run build:web
npm run preview:web
```

### 3. 微信小程序端运行

1. 打开 **微信开发者工具**（稳定版）。
2. 选择「导入项目」，目录指向仓库根目录（包含 `project.config.json`）。
3. 使用测试号或 `touristappid` 即可编译预览（核心游戏逻辑不依赖后端与云服务）。

### 4. 数值平衡模拟与测试

```bash
# 运行 Vitest 单元测试（15 项核心测试）
npm test

# TypeScript 类型检查（小程序端 + Web 端）
npm run typecheck
npm run typecheck:web

# 运行无头战斗模拟器（默认 L1..L100 多轮仿真）
npm run sim

# 运行静态数值平衡闸门
npm run check:balance
```

---

## 📁 目录结构

```text
star-sweep-game/
├── miniprogram/            # 微信小程序端源码与通用战斗内核
│   ├── game/               # 核心引擎（world / render / levels / wingmen / spawning / save / audio）
│   ├── pages/              # 小程序主页与战斗页
│   └── assets/             # 图鉴图标与 WAV 音效
├── web/                    # HTML5 Canvas 浏览器直玩适配层（Vite）
│   ├── index.html
│   └── src/
│       ├── main.ts         # 战机整备台、Canvas 适配、键鼠触控与本地高分榜
│       ├── leaderboard.ts  # 积分计算与 LocalStorage 高分榜
│       └── style.css
├── tools/                  # 无头数值模拟器与平衡闸门 CLI
│   ├── sim.ts              # 60fps 无头战斗模拟器
│   ├── balance.ts          # 策略 B 静态平衡闸门
│   ├── econModel.ts        # 经济收益与升级路径模型
│   └── weaponMapCheck.ts   # 副武器成长形状校验
├── tests/                  # Vitest 单元测试
│   └── core.test.ts
├── project.config.json     # 微信开发者工具配置（appid: touristappid）
└── .github/workflows/ci.yml
```

---

## 📄 开源协议

本项目基于 [MIT License](LICENSE) 开源。
