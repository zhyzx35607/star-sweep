// 病毒图鉴演示动画（2026-09-18，2026-09-19 补「技能提前展示」）：在弹窗里的 canvas 上跑一段极简动画。
//
// 设计要点：
// 1. 绘制**复用 render.ts 的导出函数**（renderVirusBody / renderVirusFeature /
//    renderVirusEyes / renderPlayerShip）与 fx.ts 的 FxPool，与游戏内同一套画法，
//    绝不手写仿制。
// 2. 行为层是**简化的独立模拟**：一只病毒 + 一架飞机持续开火。飞机开火参数照抄
//    world.ts:427-470 的主武器口径（弹速 620、扇形散射 0.09rad），弹道/血条/爆炸
//    粒子全部走真实渲染路径，保证"演示里看到的 = 游戏里会发生的"。
// 3. **技能提前展示**（2026-09-19 用户定稿）：演示开始 DEMO_SKILL_DELAY_MS 就放出
//    第一次技能，不等完整周期——周期表照抄手册 §5，只把「首放 cd」从游戏的 2s
//    压到 0.5s。否则 mid 要等 4.2s、ghost 要等 7.15s、summoner 要等 10s，
//    用户早翻页了，等于没演示。
// 4. **血量按「技能能否被看到」分档**（DEMO_HP_SHOTS），不是按威胁等级排。
// 5. 击破后停顿 DEMO_RESPAWN_MS 再刷新，循环演示，避免连续重开看不过来。
// 6. **速度要有参照系**（2026-09-19 用户定稿）：fast 并排一只普通病毒同线落下
//    （见 DEMO_FAST_REF_DX）。单飞的快速病毒只让人觉得"有东西在动"；并排之后
//    "本体跑完一整屏、参照体才走了六成"就是速度差本身，不需要任何文字解释。
//    ⚠ 本体的血量必须撑得住这段赛跑——否则它在 0.5s 内被打爆，一整轮都耗在
//    "死后停顿"里，而停顿期 update() 提前 return，参照体会跟着冻住（见
//    DEMO_HP_SHOTS.fast 的注释：那正是用户报的"走一会就不走了"）。
import {
  BERSERK_RAGE_SPEED,
  BERSERK_RAGE_TELEGRAPH_MS,
  FROST_FREEZE_MS,
  FROST_RANGE,
  HEAL_RANGE,
  HEALER_SELF_REGEN,
  SPORE_CLOUD_R,
  SPORE_CLOUD_RANK_R_MUL,
  SPORE_CLOUD_TTL_RANK,
  SUMMONER_CHILD_HP,
  TADPOLE_CHILD_HP,
  TADPOLE_CHILD_SIZE_RATIO,
  VIRUS_BASE_RADIUS,
  VIRUS_DEFS,
  VIRUS_MIN_RADIUS,
} from './config'
import { FxPool } from './fx'
import { renderVirusBody, renderVirusEyes, renderVirusFeature, renderPlayerShip } from './render'
import { PLAYER_R, childRank, explodeRange, type Bullet, type Ship, type Virus } from './worldTypes'
import type { VirusType } from './types'

// ---- 演示数值（全部集中在此，便于调参）----
const DEMO_DMG = 3          // 单发子弹伤害
const DEMO_FIRE_MS = 300    // 开火间隔（约 3.3 发/秒）
const DEMO_BULLET_R = 4
const DEMO_BULLET_SPEED = 620
const DEMO_BULLETS = 2      // 每轮弹道数
const DEMO_RESPAWN_MS = 1400 // 击破后停顿，再刷新病毒

// 技能提前展示量（2026-09-19 用户定稿）：游戏内所有主动技能首次释放统一走
// FIRST_ACTIVE_RELEASE_CD = 2s（手册 §0 第 82 行），演示压缩到 0.5s。
// 实现方式见 armCycle()：把周期时钟预置成「释放点 − 0.5s」。
const DEMO_SKILL_DELAY_MS = 500

// 各类型技能周期表（照抄手册 §5「周期总表（普通档）」）
//   period = telegraph + duration + recovery + cd（手册 §0 读法）
//   cast   = 周期内第几毫秒释放技能 = telegraph 结束点
//   dur    = 主动相持续（ms），仅连续型（护盾窗 / 横扫 / 冲锋 / 贴脸）用得上
// 注意 charger 是唯一被演示改短的：官方 duration 3.0s、速度 264px/s，在 210px 高的
// 小窗里会飞出画面 3 次，故压到 0.7s（够看清"预警 → 突进"即可）。
// vampire 的 cast（100）**小于** DEMO_SKILL_DELAY_MS（500），armCycle 会给出负起点，
// 这是正常且必需的——钳到 0 会让它在 100ms 就放，破坏"统一 0.5s 首放"的口径。
//
// 不在这张表里的类型 = **没有周期性主动技能**，只能靠被动 / 自触发机制演示
// （手册 §5 周期总表：「normal/fast/split/reflector —— 无主动技能」；
//   berserk 是 threshold 阈值型——它的"技能"是跌破 50% 血自动进入狂暴，
//   没有 telegraph / cd 可排期，因此同样不进这张表）。它们不需要 armCycle，
// tickCycle 恒返回 false，行为分支里也不该出现 fired 判定。
interface DemoSkillCycle {
  period: number
  cast: number
  dur: number
}
const DEMO_CYCLE: Partial<Record<VirusType, DemoSkillCycle>> = {
  mid:      { period: 4200,  cast: 500,  dur: 350 },  // 0.5+0.35+0.35+3
  shield:   { period: 6500,  cast: 650,  dur: 2500 }, // 0.65+2.5+0.35+3
  slow:     { period: 4250,  cast: 600,  dur: 350 },  // 0.6+0.3+0.35+3
  fan:      { period: 6450,  cast: 900,  dur: 1000 }, // 0.9+1.0+0.35+4.2
  tadpole:  { period: 3200,  cast: 550,  dur: 350 },  // 0.55+0.3+0.35+2
  summoner: { period: 10000, cast: 500,  dur: 400 },  // 0.5+0.4+0.35+cd(后放 10s)
  ghost:    { period: 7150,  cast: 700,  dur: 1100 }, // 0.7+1.1+0.35+5
  spore:    { period: 9750,  cast: 600,  dur: 800 },  // 0.6+0.8+0.35+cd(普通 8)
  charger:  { period: 8950,  cast: 600,  dur: 700 },  // 0.6+3.0(演示压短)+0.35+5
  vampire:  { period: 500,   cast: 100,  dur: 100 },  // 0.1+0.1+0.05+0.25（0.5s 一拍）
  devourer: { period: 2000,  cast: 0,    dur: 250 },  // 0+0.25+0.35+1.4（cast=0 即刻释放）
  healer:   { period: 3400,  cast: 550,  dur: 500 },  // 0.55+0.5+0.35+2.0
  frost:    { period: 4550,  cast: 750,  dur: 450 },  // 0.75+0.45+0.35+3
}

// 飞机站位（相对画面高度的比例）。下移到 0.78 用来吃掉下方留白——
// 病毒活动区在上半部（0.18~0.42），飞机靠下既能让弹道更长、观感更舒展，
// 也给「磁吸牵引」「追踪撞击」留出足够的纵向行程。
const SHIP_Y_RATIO = 0.78
// 追踪类：飞机左右游走的中心线（比静止位置略高一点，避免贴边）
const SHIP_TRACK_Y_RATIO = 0.8
// 磁吸类：飞机被拽近后重新甩回的位置
const SHIP_MAGNET_RESET_Y_RATIO = 0.88

// 每类病毒的演示血量（单位＝「几发打死」，× DEMO_DMG 即实际血量）。
// 分档依据是**技能能否被完整看到**：技能现在 0.5s 就放（DEMO_SKILL_DELAY_MS），
// 血量只要撑到「第一次技能演完 + 一点余韵」就够，不必撑满整个周期。
// 实测命中速率约 6.27 发/秒（射速 300ms × 2 弹道，扣掉空放）：
//   - 亡语型 / 看一眼就懂（normal/fast/split/explode）→ 3~11 发
//   - 单次施法即完整（fan/tadpole/summoner/ghost/track/magnet）→ 15~19 发
//   - 冲锋要看完突进（charger）→ 21 发
//   - 能看到第二次施法更好（mid/slow）→ 32 发
//   - 护盾要跨过免疫窗（打上去不掉血）才看得到破盾 → 30 发
//   - 吸血自身在回血，血量必须按「**净**伤害速率」反推（见下）
//   - 两个被动型按「机制自身的周期」反推（见下 spore / reflector）
const DEMO_HP_SHOTS: Partial<Record<VirusType, number>> = {
  normal: 3,
  // fast 是唯一需要"长时间"的无技能型：它的信息就是速度差，而速度差只能靠一段
  // 足够长的同线赛跑才看得懂（见下方 DEMO_FAST_REF_DX）。
  // 3 发（9 血）0.48s 就爆，一轮 1.88s 里有 1.4s 是"死后停顿"——而停顿期 update()
  // 会在 `v.dead` 分支提前 return，**参照体也跟着冻结**；respawn 再把它拉回同一起
  // 跑线，于是它永远只在顶部十几像素里打转（这正是用户看到的"走一会就不走了"）。
  // 32 发（96 血 ≈ 5.1s）刚好盖住本体跑完一次全屏所需的 4.95s（294px ÷ 59.4px/s）：
  // 本轮结束时本体已换屏，参照体只走 128px（约六成屏高）——快慢对比一眼可辨。
  // （再要演"套圈"得 11s 才有一次，超出图鉴演示的合理时长，故不演。）
  fast: 32,
  split: 5, explode: 11,
  shield: 30,
  fan: 15, magnet: 18, track: 19, charger: 21,
  tadpole: 16, summoner: 18, ghost: 18,
  // vampire 不能沿用"血量 = 能撑住的输出量"这套算法——它每 0.5s 回 ceil(5%maxHp)，
  // 等效自愈 10%/s，而飞机输出只有约 18.8hp/s。血量给得越高，"回血占比"反而越大、
  // 活得越久（90 血净掉 8.8/s≈10s，120 血净掉 6.8/s≈18s，是发散的）。所以：
  //   血量 90（30 发）→ 单拍回 5，自愈 10/s，净掉 8.8/s ≈ 10s；
  //   再靠「供体血池有限」把尾巴收掉——吸干后自愈归零，立刻转入正常掉血节奏。
  // 这恰好就是图鉴里那句"硬磨只会陷入消耗战"的字面演示。
  vampire: 30,
  // devourer 不吸血、不吃自己的转化收益（普通档不生长），按普通输出量算即可：
  // 两只猎物分别在 0.5s / 2.5s 被转化，之后留一点余韵给它被打死。
  devourer: 25,
  // spore 的血量**几乎不影响存活时长**——它的主动云在 0.5s 生成后就把自己整个罩住
  // （半径 = 本体 r=42，正好盖住命中判定圈 r+6），3s 内子弹全被云吞掉、一滴血不掉。
  // 所以时长 = 0.5s(施法) + 3s(云 TTL) + 云散后的收尾，血量只决定第三段有多长。
  // 给 10 发：既保证施法前（0.5s、约 9.4 血）绝不可能先死，云散后又有约 1.2s 收尾，
  // 一滴不差地演完「预警 → 放云 → 云吃弹 → 云散 → 被打死 → 死亡云」全链。
  spore: 10,
  // reflector 是被动型（无主动技能），要演的只有「扇区在转」。扇区以 1.25 rad/s
  // 旋转、5.03s 转一圈，而子弹恒从正下方射入（入射角≈π/2）——第一个格挡窗落在
  // 0.66~1.86s，其后要等下一圈才再挡。所以血量必须撑过 1.86s 并让扇区转过明显一段弧：
  // 21 发（63 血）→ 1.86s 时已掉 12.4 血，余 50.6 血按 18.8hp/s 再撑 2.7s，
  // 存活 4.55s ≈ 扇区转过 0.9 圈，肉眼能把"扫过去"看全。
  reflector: 21,
  // berserk 是 **threshold 阈值型**（virusAbilities.ts:124 / virusBehavior.ts:412-428）：
  // 跌破 50% 血立刻狂暴（BERSERK_RAGE_TELEGRAPH_MS = 0，无蓄力硬直），速度从原生
  // 42px/s 直接跳到 BERSERK_RAGE_SPEED = 224px/s（快速病毒 ×1.7，即 **5.3 倍**）。
  // 它没有"第一发技能"可以提前展示，整段演示就是「慢速爬行 → 突然飙速」这一次
  // 状态切换（外加渲染层的红色脉动）。所以血量要按「狂暴阶段本身够长」反推：
  //   狂暴阶段时长 = (血量 ÷ 2) ÷ 命中速率 —— 与血量**同比例**，给得越多看得越久。
  // 22 发（66 血）：1.92s 触发狂暴 / 狂暴阶段 2.03s / 3.95s 击破。狂暴期内病毒以
  // 100.8px/s（= 224 × 0.45 观感系数）横穿一次全屏，提速对比一眼可辨。
  // 给默认档的 5 发则是 0.5s 就爆——那正是用户报的「都没看出效果就死了」。
  berserk: 22,
  // healer 是**第二个"血量不能按'能撑几发'来给"的类型**（第一个是 vampire，见上）：
  // 被动再生 HEALER_SELF_REGEN.normal = 10%/s 是按**自身 maxHp** 回涨的
  // （virusBehavior.ts:155-161，走自愈、不走治疗总量闸），即回血速率 = 0.1·maxHp，
  // 而飞机输出恒为 18.8hp/s。于是
  //   净掉血 = 18.8 − 0.1·maxHp，**平衡血量 = 188 血（62.7 发）**：
  //     maxHp ≥ 188 → 回血 ≥ 掉血 → **永远打不死**（演示会卡在那儿不刷新，最危险的一档）；
  //     maxHp < 188 → 存活 T = maxHp / (18.8 − 0.1·maxHp)，随血量**加速变长**（斜率型）。
  // 30 发（90 血）→ T = 90/9.8 ≈ **9.2s**（实测 9177ms）：够跑完 3 次群体治疗
  // （首放 0.5s，之后每 3.4s 一次：0.5 / 3.9 / 7.3s），伤员血弧能一格一格涨三次。
  // 再多就纯是拖时间了（35 发已 12.0s），9s 接近图鉴能接受的时长上限。
  healer: 30,
  // frost 没有自愈，按标准命中速率算即可。它的机制链是
  // 「预警 0.5s → 霜环扩散 0.4s → 冻结玩家 2.2s → 解冻」——冻结段本身就占 2.2s，
  // 所以血量必须撑过 2.7s 才看得完一次完整冻结。24 发（72 血 ≈ 3.83s）刚好：
  // 2.7s 冻结结束时还剩约 21 血，留出 1.1s 的"解冻后被打死"收尾，不是戛然而止。
  frost: 24,
  mid: 32, slow: 32,
}
const DEMO_HP_DEFAULT = 5

// 分裂演示：子体数量与再分裂层数。
// 数量**直读 config**：VIRUS_DEFS.split.splitCount = 3（普通档基线；精英+ 按
// SPLIT_RANK_BONUS 加成到 4/5/6，图鉴演示统一取普通档）。
// 2026-09-19 用户反馈修正：此前这里写死 2，与图鉴那句「死亡时分裂成 3 只子体」
// 和 config 的 3 都对不上——演示少演了一只。
const DEMO_SPLIT_COUNT = VIRUS_DEFS.split.splitCount
// 深度 = RANK_MODS.normal.splitDepth = 2：普通档只分裂一层，子体 splitLevel = 1。
const DEMO_SPLIT_DEPTH = 2

// ---- 配合单位（companions）：三类技能 + 一类速度对照，都必须有"第二只病毒"在场 ----
// 前三者的共同点是**作用于其他病毒，而不是飞机**，所以飞机在场也帮不上忙：
//   - mid     推挤波：循环遍历 world.viruses，只推病毒（virusBehavior.ts:54-71）
//   - vampire 吸血：drainDonor 遍历 world.viruses，抽不到飞机（world.ts:743-752）
//   - devourer 吞噬：devourTarget 遍历 world.viruses，只能转化「次一级」单位（world.ts devourTarget：boss→miniboss / miniboss→elite / elite→normal，普通个体额外要求分裂级数严格高于目标）
// 用户反馈的"吸血/吞噬演示不出效果"，根因就是场上只有飞机 + 一只病毒。
// 第四类 fast 用途不同：它不是技能的作用对象，而是**速度参照物**——并排一只普通病毒
// 同线落下，"快"才有比较基准（见 DEMO_FAST_REF_DX）。
// 四者一律**不可被击**（不在 pickHitTarget 的候选里）——被打死就没有对象可作用了。

const DEMO_COMPANION_R = 22
// mid：左右各一只，对称飞出去才看得出"向外推开"。DX 取 68 是两头夹出来的：
// 推挤力随距离衰减（1 − d/240），站太远推不动；而画面只有 300px 宽，站太靠边
// 又会被夹到墙边、可用位移反而变小。实测合位移约 66px（checkDemoSkills 钉住）。
const DEMO_MID_COMPANION_DX = 68
const DEMO_MID_COMPANION_Y_RATIO = 0.56
const DEMO_MID_PUSH_RANGE = 240 // 照抄手册 §3.2.2：全衔级 240px

// vampire：1 只供体，站在吸取范围内（VAMPIRE_DRAIN_RANGE = 170，config:216）。
// 放在本体右下方 96px 处——够近（< 170）保证每拍都吸得到，又够开不挡住本体。
// 血池**有限**（不像 mid 陪练给 9999）：吸到 1 血后 drainDonor 的 `hp <= 1` 就跳过它，
// 吸血立刻停摆，演示自然收尾。这也是游戏里"供体只到 1 血不死"的字面复现。
const DEMO_DRAIN_RANGE = 170
const DEMO_DRAIN_PCT = 0.05
const DEMO_DONOR_DX = 96
const DEMO_DONOR_Y_RATIO = 0.44
const DEMO_DONOR_R = 28
const DEMO_DONOR_HP = 48

// devourer：2 只猎物，站在转化范围内（行为距离 = 自身半径 + DEVOURER_RANGE(100) = 142）。
// 放在本体左右下方 78px 处：距离 83px，稳在范围内；半径 26 < 本体 42，满足体型守卫。
// 猎物衔级 = 普通、分裂层数 = 0 < 吞噬者(2)，满足"普通个体只有分裂等级高于对方才转化"
// 的新前置（world.ts devourTarget）。转化后体型会长到与本体一致（virusDemo.devour），
// 所以站位要留出增量——78 + 42 = 120 < 150，不会半边压在墙上。
const DEMO_PREY_DX = 78
const DEMO_PREY_Y_RATIO = 0.56
const DEMO_PREY_R = 26
const DEMO_DEVOUR_RANGE = 100
// 猎物的血量池：游戏里同衔级普通病毒的池 = devourer 池 × (hpMul 1.0 ÷ 1.4) = 0.714 倍
// （config VIRUS_DEFS，直接相除得出，避免手写常数两边漂移）。2026-09-19 定稿后转化
// **不再动血量**，所以这个比例在画面上已不可见（血弧只认 hp÷maxHp）——保留只是为了让
// 演示里的绝对数值仍与游戏同源，而不是凭空捏一个"9999"。
const DEMO_PREY_HP_MUL = VIRUS_DEFS.normal.hpMul / VIRUS_DEFS.devourer.hpMul
// 猎物的受伤比例（演示摆位，非游戏常量）：0.7 = 带伤上场。
// 必须是 <1，否则满血无血弧，"转化前后血量一样"这件事就无从判断。
const DEMO_PREY_WOUND_RATIO = 0.7

// ---- 快速病毒（fast）：并排一只普通病毒做速度参照（2026-09-19 用户定稿）----
// 单飞的快速病毒没有参照系，观众只觉得"有个东西在动"；并排同线放一只普通病毒，
// 速度差立刻变成看得见的"越拉越开"：本体 132px/s、参照体 56px/s（config VIRUS_DEFS），
// 2.36 倍——乘上 0.45 观感系数后是 59.4 vs 25.2px/s，5.1s 一轮里本体跑完 303px
// （换屏一次），参照体只走 128px（约六成屏高），落差一眼可辨。
// 两者只比速度，故参照体取**同尺寸**，不掺体型差。
// 不演"套圈"：追上参照体需要 11s（相对速度 34.2px/s 走完 294px 行程），
// 超出图鉴演示的合理时长；一次"跑完一屏 vs 只走六成"已经把 2.36 倍说清楚了。
const DEMO_FAST_REF_DX = 96  // 并排中心间距：两只 r=42 之间留 12px 缝，互不重叠
const DEMO_FAST_REF_R = 42   // 与本体同尺寸（图鉴普通 t3 半径）

// ---- 偏转扇区（reflector）：被动型，没有主动技能，要演的只有「扇区在转」----
// 扇区中心角 = phaseTimer × 角速度（virusBehavior.ts:406 累加 phaseTimer，
// world.ts:833 用它当扇区朝向），半张角 0.75 rad，入射角偏差 ≤0.75 rad 即整发无效
// （world.ts:831-836 判定 + W:1120-1126 结算）。
// 角速度 1.25 rad/s → 转一圈 2π/1.25 ≈ **5.03s**，这就是本类型血量要撑到的量级。
// 注意：普通档的"概率吸收"是 0（REFLECT_ABSORB_RATE.normal = 0，那是精英+ 30% 起的
// 份额），所以演示里**不该出现「吸收」飘字**——只出「偏转」，这不是漏演。
const DEMO_REFLECT_ANG_SPEED = 1.25
const DEMO_REFLECT_HALF = 0.75

// ---- 孢子云（spore）：主动云 + 死亡云，半径口径不同，别混用 ----
//   主动云 r = max(VIRUS_MIN_RADIUS, round(v.r))                 → 普通 t3 = 42（与本体齐平）
//   死亡云 r = max(SPORE_CLOUD_R, round(v.r × 死亡倍率))          → 普通 t3 = max(54,84) = 84
// 两者 TTL 都是 SPORE_CLOUD_TTL_RANK[普通] = 3s；云吞的是「穿过它的玩家子弹」
// （combatFlow.ts:104-118），不吞持续伤害。
// 死亡云明显更大，这是它最好认的特征——演示里那一圈放大本身就是信息。
const DEMO_SPORE_MIN_R = VIRUS_MIN_RADIUS

// ---- 治疗病毒（healer）：被动自愈 + 群体治疗，两个机制都要伤员在场才看得全 ----
// 1) 被动再生：HEALER_SELF_REGEN.normal = 10%/s（按**自身 maxHp** 每秒回涨，
//    virusBehavior.ts:155-161）。全衔级生效，不走治疗总量闸。
// 2) 群体治疗：技能 active 相遍历 world.viruses（virusBehavior.ts:163-174），
//    给 HEAL_RANGE(180) 内**每个未满血**的病毒补 ceil(目标maxHp × 8% × 衔级系数)。
//    前置条件（world.ts:813）要求场内存在血量 < 75% maxHp 的盟友，否则技能不释放。
// 所以演示必须有伤员——而且必须**带伤上场**：满血目标既治不了、也放不出技能。
// 站位取 74px 横偏（与本体距离约 79px）：稳在 180 内，又留得开、不挡本体。
const DEMO_HEAL_RANGE = HEAL_RANGE              // 180（config:154）
const DEMO_HEAL_PCT = 0.08                      // 单次治疗量 = 目标 maxHp × 8%（HEAL_RANK_MUL.normal = 1）
const DEMO_SELF_REGEN = HEALER_SELF_REGEN.normal // 0.10 = 每秒回自身 maxHp 的 10%
const DEMO_HEAL_ALLY_R = 26
const DEMO_HEAL_ALLY_HP = 60                    // 伤员满血血量（只用来画血弧，不参与任何结算）
const DEMO_HEAL_ALLY_HP_RATIO = 0.4             // 上场即 40% 血：留出 3 次治疗（每次 +8%）的可见缺口
const DEMO_HEAL_ALLY_DX = 74
const DEMO_HEAL_ALLY_Y_RATIO = 0.56

// ---- 寒霜新星（frost）：冻结玩家，不是减速 ----
// 周期 4.55s（0.75 tell + 0.45 dur + 0.35 rec + cd 3，手册 §5），触发范围 175px。
// 效果是**冻住**：ship.frozenUntil = now + 2200ms，期间 world.ts:423 直接把玩家移动
// 向量 k 归零——怎么推都不动，跟 slow 的"保留 40% 移速"是两个机制。
// 演示的难点是：飞机本来就静止，"不能移动"根本演不出来。所以给飞机一段**常态
// 左右游走**当背景运动（手法与 track 分支同源：那里也是靠飞机走位来凸显"锁定追踪"），
// 游走中突然整个定住 2.2s，"被冻住"立刻成了看得见的事实。
// 这不是给 frost 编新行为——冻结的时长/范围/霜环/飘字全部照抄游戏，游走只负责
// 提供"被冻住"所需的对照运动（与 track 的飞机游走同一性质）。
const DEMO_FROST_RANGE = FROST_RANGE            // 175（config:245）
const DEMO_FROST_FREEZE_MS = FROST_FREEZE_MS    // 2200（config:247）
// 游走幅度取 0.14W = 42px，**这是上界、不是随手给的**：子弹从飞机位置竖直上飞，
// 到病毒高度时横向只散开约 3.4px（vx = sin(0.045)×620 ≈ 27.9px/s × 0.122s），
// 而病毒命中圈是 r + 6 = 48px。飞机离中线超过约 51px 就会出现"打不中"的空窗，
// 命中速率随之掉档、血量→时长的换算立刻失真（实测幅度给 66px 时，存活从
// 3.8s 虚涨到 5.4s，还多演了一次冻结）。42px 留足余量，全程可击。
const DEMO_FROST_DRIFT_AMP = 0.14
// 游走角速度 rad/s（与 track 的 0.9 同档 → 周期约 7s）。
// **必须用累加相位、不能用 sin(secs × ω)**：冻结那 2.2s 里相位不推进，解冻后若按
// 绝对时间取值，飞机就得"追上"欠下的相位——实测第二次冻结结束时它一帧跳 81px
// （第一次结束时跳 15px）。游戏里玩家只是推不动、解冻后位置连续，故必须接着走。
const DEMO_FROST_DRIFT_OMEGA = 0.9

// ---- 演示用的最小 Ship 桩：只填 renderPlayerShip / 行为层会读的字段 ----
function makeShip(x: number, y: number): Ship {
  return {
    index: 0,
    x, y,
    tx: x, ty: y,
    lives: 1, maxLives: 1,
    invincibleUntil: 0,
    slowUntil: 0,
    slowPct: 1,
    frozenUntil: 0,
    fireTimer: 0,
    wingId: '',
    downed: false,
    dead: false,
    rescueUntil: 0,
    brain: null,
    persona: undefined as unknown as Ship['persona'],
    lastAiState: null,
    wing: undefined as unknown as Ship['wing'],
  }
}

// ---- 演示用的最小 Virus 桩：字段与 spawning.spawnVirus 同源，非演示字段给中性默认值 ----
// opts 允许覆写血量/半径/分裂层数，供「分裂子体」与「按类型分档血量」复用。
function makeVirus(
  type: VirusType,
  W: number,
  H: number,
  opts: { hp?: number; r?: number; splitLevel?: number; x?: number; y?: number } = {},
): Virus {
  const r = opts.r ?? 42 // 普通 t3 半径（与图鉴图标一致）
  const hp = opts.hp ?? (DEMO_HP_SHOTS[type] ?? DEMO_HP_DEFAULT) * DEMO_DMG
  return {
    id: 1,
    type,
    rank: 'normal',
    sizeTier: 3,
    x: opts.x ?? W * 0.5,
    y: opts.y ?? H * 0.22,
    vx: 0, vy: 0,
    // 2026-09-26：演示桩不参与减伤/路径机制，给中性默认值
    drMul: 1,
    r, baseRadius: r, sizeScale: 1,
    hp, maxHp: hp,
    splitLevel: opts.splitLevel ?? DEMO_SPLIT_DEPTH,
    splitCount: DEMO_SPLIT_COUNT,
    speed: VIRUS_DEFS[type].speed,
    generation: 0,
    lineageId: 1, coinBudget: 0,
    bossSkillPending: false, bossWarningUntil: 0, bossRecoverUntil: 0,
    bossSkillWaiting: false, bossPhaseTwo: false, bossChargeDamage: 0,
    dead: false,
    shieldOn: false, shieldUntil: 0, enteringUntil: 0,
    phaseTimer: 0, actionTimer: 0, skillTimer: 0, auraTimer: 0, shotTimer: 0,
    alerted: false,
    homing: false,
    priming: false, primeTimer: 0,
    dashUntil: 0,
    sterile: false,
    summonerId: undefined,
    summonerDepth: 0,
    slowUntil: 0, slowPct: 0,
    dotDps: 0, dotUntil: 0, dotSource: 'dot',
    shredPct: 0, shredUntil: 0,
    orbCd: 0,
    rootedUntil: 0, knockUntil: 0, silenceUntil: 0,
    continuousAccum: null, continuousTickAt: 0,
    capNoticeAt: 0, capWindowAt: 0, capWindowSum: -1,
    healWindowAt: 0, healWindowSum: -1,
    guardUntil: 0,
    abilityTargetX: 0, abilityTargetY: 0,
    fanLockAngle: 0, fanSweepAt: 0,
  }
}

// 演示血量的实际值（供自检脚本与调试读取）
export function demoHpFor(type: VirusType): number {
  return (DEMO_HP_SHOTS[type] ?? DEMO_HP_DEFAULT) * DEMO_DMG
}

export interface DemoSize { W: number; H: number }

export class VirusDemo {
  private canvas: WechatMiniprogram.Canvas | null = null
  private ctx: any
  private W: number
  private H: number
  private type: VirusType
  private startAt = 0
  private rafId = 0
  private running = false
  private v: Virus
  private children: Virus[] = [] // 分裂子体 / 蝌蚪子代 / 召唤复制体（统一走这套渲染+命中+清理）
  // 配合单位（mid 的推挤对象 / vampire 的供体 / devourer 的猎物 / fast 的速度参照）：
  // 前三种技能只作用于「其他病毒」而不作用于飞机，场上没有第二只病毒就无从展现；
  // fast 则要靠一只并排的普通病毒当参照，速度差才看得出来。全部不可被击。
  private companions: Virus[] = []
  // 与 companions 一一对应的站位（回位弹簧的目标点）。不放进 Virus —— 那是游戏
  // 类型，不该为演示加字段。
  private companionHome: Array<{ x: number; y: number }> = []
  private ship: Ship
  private simT = 0          // 帧间隔累计（ms），只用于求 dt
  private skill: DemoSkillCycle | null = null
  private cycleMs = 0       // 当前技能周期已过时间（ms）
  private cycleFired = false // 本周期是否已释放过技能（离散型去重用）
  private ghostTargetX = 0  // ghost 用：预警阶段算好的传送落点
  private ghostTargetY = 0
  private fanLock = 0       // fan 用：telegraph 阶段锁定玩家得到的扫掠基准角
  private freezeUntil = 0   // frost 用：冻结玩家的截止时刻（绝对 ms，对应 ship.frozenUntil）
  private frostPhase = 0    // frost 用：飞机游走的**累加相位**（冻结期不推进，见 DEMO_FROST_DRIFT_OMEGA）
  private bullets: Bullet[] = []
  // 孢子云（仅 spore）：与 world.clouds 同构的玩法实体 —— {x, y, r, until}。
  // until 存**毫秒绝对时刻**（与 update 收到的 t 同源），逐帧过滤过期云。
  private clouds: Array<{ x: number; y: number; r: number; until: number }> = []
  private fireTimer = 0     // 主武器冷却（ms）
  private nowMs = 0         // 本帧绝对时刻（ms）；孢子云要用它算过期点，
                            // 而击破路径（killVirus）拿不到 update 的 t，故存一份
  private deadAt = -1       // 病毒被击破的时刻（ms），-1 表示存活
  private fx: FxPool        // 真实特效池（粒子/冲击环），爆炸观感与游戏一致

  constructor(ctx: any, size: DemoSize, type: VirusType) {
    this.ctx = ctx
    this.W = size.W
    this.H = size.H
    this.type = type
    this.skill = DEMO_CYCLE[type] ?? null
    this.v = makeVirus(type, size.W, size.H)
    this.ship = makeShip(size.W * 0.5, size.H * SHIP_Y_RATIO)
    this.v.y = size.H * 0.2
    this.fx = new FxPool(false, Math.random, size.W, size.H)
    this.fireTimer = DEMO_FIRE_MS
    this.armCycle()
    this.spawnCompanions()
  }

  // 技能时钟预置：让首次技能正好落在 DEMO_SKILL_DELAY_MS 之后。
  // cycleMs 从「释放点 − 延迟」起步，于是 tickCycle 在 t=0.5s 首次越过释放点。
  // 允许为负：vampire 的 cast=100 < 延迟 500，钳到 0 会让它在 100ms 就放掉。
  private armCycle() {
    const sk = this.skill
    this.cycleMs = sk ? sk.cast - DEMO_SKILL_DELAY_MS : 0
    this.cycleFired = false
  }

  // 推进一步技能时钟；返回「本帧是否到达释放点」（离散型技能据此触发一次）。
  // 周期末回绕，所以长命病毒能重复演示（mid 4.2s 一轮 → 5s 生命里能看两轮）。
  //
  // 两个顺序上的坑：
  //   1. **必须先回绕再判定**。devourer 的 cast=0，若先判定，回绕帧会「触发 → 立刻
  //      重置 cycleFired」→ 下一帧再触发一次，连放两次。
  //   2. **条件不足时不消费本次释放**。vampire 要求自身有伤且有供体、devourer 要求
  //      场上有猎物（照抄 world.ts:812-825 hasAbilityTarget）。照放会"放了个空技能"，
  //      然后白等一整个周期——演示里表现为"技能没了"。
  private tickCycle(dt: number, canCast: boolean): boolean {
    const sk = this.skill
    if (!sk) return false
    this.cycleMs += dt
    if (this.cycleMs >= sk.period) {
      this.cycleMs -= sk.period
      this.cycleFired = false
    }
    if (this.cycleFired || this.cycleMs < sk.cast) return false
    if (!canCast) return false
    this.cycleFired = true
    return true
  }

  // 本次技能能否释放（对应 world.ts:812-825 的 hasAbilityTarget）
  private canCastSkill(): boolean {
    if (this.type === 'vampire') return this.v.hp < this.v.maxHp && this.findDonor() !== null
    if (this.type === 'devourer') return this.findPrey() !== null
    // healer：180px 内必须有血量 < 75% maxHp 的盟友，没有就不放（不放空枪）。
    // frost：飞机必须在 max(175, r + PLAYER_R) 内才冻得住（world.ts:820-823）。
    if (this.type === 'healer') return this.findInjuredAlly() !== null
    if (this.type === 'frost') {
      return Math.hypot(this.ship.x - this.v.x, this.ship.y - this.v.y)
        <= Math.max(DEMO_FROST_RANGE, this.v.r + PLAYER_R)
    }
    return true
  }

  // 吸血供体：吸取范围内 hp 最高的非吸血病毒（hp≥2）。照抄 world.ts:743-752。
  private findDonor(): Virus | null {
    const v = this.v
    let best: Virus | null = null
    for (const c of this.companions) {
      if (c.dead || c.type === 'vampire' || c.hp <= 1) continue
      if (Math.hypot(c.x - v.x, c.y - v.y) > DEMO_DRAIN_RANGE) continue
      if (!best || c.hp > best.hp) best = c
    }
    return best
  }

  // 吞噬目标：自身半径+100px 内**最近**的、属于「次一级」的其他类型病毒。
  // 照抄 world.ts devourTarget（devourer 不转化 devourer，所以转化过的猎物自动出局）：
  // 只能吞次一级衔级（boss→miniboss / miniboss→elite / elite→normal，normal 已是
  // 最低衔级）；普通个体额外要求自身分裂级数严格高于目标。
  private findPrey(): Virus | null {
    const v = this.v
    let best: Virus | null = null
    let bestD = v.r + DEMO_DEVOUR_RANGE
    const belowRank = childRank(v.rank)
    for (const c of this.companions) {
      if (c.dead || c.type === 'devourer') continue
      if (c.rank !== belowRank) continue
      if (v.rank === 'normal' && v.splitLevel <= c.splitLevel) continue
      if (c.r > v.r) continue
      const d = Math.hypot(c.x - v.x, c.y - v.y)
      if (d < bestD) { bestD = d; best = c }
    }
    return best
  }

  // 伤员：HEAL_RANGE 内血量 < 75% maxHp 的其他病毒。判据照抄 world.ts:726-738
  // injuredAlly（取比例最低者），调用参数照抄 world.ts:813（range = HEAL_RANGE、
  // hpRatio = 0.75）。演示里两只伤员血量一致，取谁都一样。
  private findInjuredAlly(): Virus | null {
    const v = this.v
    for (const c of this.companions) {
      if (c.dead || c.hp >= c.maxHp) continue
      if (c.hp / Math.max(1, c.maxHp) >= 0.75) continue
      if (Math.hypot(c.x - v.x, c.y - v.y) > DEMO_HEAL_RANGE) continue
      return c
    }
    return null
  }

  // 治疗一次（照抄 virusBehavior.ts:163-174）：遍历场上其他病毒，HEAL_RANGE 内每个
  // **未满血**的都补 ceil(maxHp × 8% × HEAL_RANK_MUL)，成功则飘一个青色「+」。
  // 两个必须照抄、不能"顺手加工"的细节：
  //   1. 飘字就是字面量 '+'（游戏里那串 addText 不带数字），这里不自作主张加数值；
  //   2. **不治疗自己**（游戏里 `if (other.id === v.id) continue`）——healer 的自身
  //      回复只走被动再生那条路，技能不吃自己。演示的 companions 天然不含本体，等价。
  // 单 healer 的治疗量（8% / 3.4s ≈ 2.35%/s）远低于治疗总量闸的恢复率（5%/s），
  // 故不必模拟令牌桶（照 world.ts:718-720 的口径：闸是为多 healer 叠加准备的）。
  private healAllies(): number {
    const v = this.v
    let healed = 0
    for (const c of this.companions) {
      if (c.dead || c.hp >= c.maxHp) continue
      if (Math.hypot(c.x - v.x, c.y - v.y) > DEMO_HEAL_RANGE) continue
      const amount = Math.min(Math.ceil(c.maxHp * DEMO_HEAL_PCT), c.maxHp - c.hp)
      if (amount <= 0) continue
      c.hp += amount
      this.fx.addText(c.x, c.y - c.r - 6, '+', '#4dd0e1')
      healed++
    }
    return healed
  }

  // 吸血一次（照抄 virusBehavior.ts:257-266）：抽 min(供体hp−1, ceil(自身maxHp×5%))；
  // 供体只到 1 血不死，吸血者血量可越过 maxHp（2026-09-16 起无上限）。
  // 注意非 Boss 衔级**没有连线视觉**，只有两处飘字——Boss 那圈吸血脉冲环在
  // bossBehavior.ts:301，不属于图鉴要演示的普通个体。
  private drain() {
    const donor = this.findDonor()
    if (!donor) return
    const v = this.v
    const amount = Math.max(1, Math.min(Math.max(0, donor.hp - 1), Math.ceil(v.maxHp * DEMO_DRAIN_PCT)))
    if (amount <= 0) return
    donor.hp -= amount
    v.hp += amount
    this.fx.addText(donor.x, donor.y - donor.r - 6, `-${Math.round(amount)}`, '#c2185b')
    this.fx.addText(v.x, v.y - v.r - 6, `+${Math.round(amount)}`, '#ef9a9a')
  }

  // 吞噬一次（照抄 world.ts:790-812 devourConvert）：猎物变成与本体同衔/同体型/
  // 同分裂深度的 devourer，**保留存活**（不是击杀，不计奖励）。
  // 血量（2026-09-19 用户定稿终版）：**hp 与 maxHp 一个都不动**——转化只改身份。
  // 演示里唯一的证据是「血弧转化前后一样长」，所以猎物必须**带伤上场**（残血进去还是
  // 残血）；满血进场的猎物没有血弧，转化前后都看不见血条，等于没有证据
  // （见 spawnCompanions 的 DEMO_PREY_WOUND_RATIO）。
  private devour() {
    const prey = this.findPrey()
    if (!prey) return
    const v = this.v
    prey.type = 'devourer'
    prey.rank = v.rank
    prey.r = v.r
    prey.baseRadius = v.baseRadius
    prey.sizeScale = v.sizeScale
    prey.splitLevel = v.splitLevel
    prey.shieldOn = false
    prey.shieldUntil = 0
    // hp / maxHp 一律不动（world.ts 同口径）——转化只改身份，不改血量

    // 体型长到与本体一致后重新夹回画面内，避免半边压在墙上
    prey.x = Math.max(prey.r + 2, Math.min(this.W - prey.r - 2, prey.x))
    prey.y = Math.max(prey.r + 2, Math.min(this.H - prey.r - 2, prey.y))
    this.fx.boom(prey.x, prey.y, '#9c27b0', 8)
    this.fx.rings.push({
      x: prey.x, y: prey.y, r: prey.r / 2, maxR: prey.r + 40,
      ttl: 0.45, maxTtl: 0.45, color: '#9c27b0',
    })
    this.fx.addText(prey.x, prey.y - prey.r - 8, '转化!', '#9c27b0')
  }

  // 配合单位：按类型放置。三者都免疫伤害（不进 pickHitTarget 候选），
  // 否则会被子弹打死，技能就失去了作用对象。
  private spawnCompanions() {
    this.companions = []
    this.companionHome = []
    const add = (type: VirusType, r: number, x: number, y: number, hp: number, hpRatio = 1, splitLevel?: number) => {
      const c = makeVirus(type, this.W, this.H, { hp, r, x, y, splitLevel })
      // hpRatio < 1 = 带伤上场（healer 的伤员、devourer 的猎物），血弧一开场就短一截。
      // 这两类配合单位必须带伤，否则机制没有可视证据：healer 要看血弧**变长**（治愈），
      // devourer 要看血弧**一动不动**（转化不回血）。
      c.hp = Math.max(1, Math.round(c.maxHp * hpRatio))
      c.vx = 0
      c.vy = 0
      this.companions.push(c)
      this.companionHome.push({ x, y })
    }
    if (this.type === 'mid') {
      for (const side of [-1, 1]) {
        add('normal', DEMO_COMPANION_R,
          this.W * 0.5 + side * DEMO_MID_COMPANION_DX,
          this.H * DEMO_MID_COMPANION_Y_RATIO, 9999)
      }
    } else if (this.type === 'vampire') {
      add('normal', DEMO_DONOR_R,
        this.W * 0.5 + DEMO_DONOR_DX,
        this.H * DEMO_DONOR_Y_RATIO, DEMO_DONOR_HP)
    } else if (this.type === 'devourer') {
      // 猎物**带伤上场**：2026-09-19 定稿是"转化时血完全不动"，唯一可视证据就是
      // "血弧转化前后一样长"；满血进场则转化前后都没有血弧（满血无弧），等于没证据。
      // 池按游戏真实比例给（普通 1.0 : devourer 1.4），保持演示数值与游戏同源。
      const preyPool = Math.round(this.v.maxHp * DEMO_PREY_HP_MUL)
      for (const side of [-1, 1]) {
        // 猎物分裂级数必须严格低于吞噬者（演示里吞噬者 DEMO_SPLIT_DEPTH=2），
        // 才能演示"普通个体只有分裂等级高于对方才会转化"。
        add('normal', DEMO_PREY_R,
          this.W * 0.5 + side * DEMO_PREY_DX,
          this.H * DEMO_PREY_Y_RATIO, preyPool, DEMO_PREY_WOUND_RATIO, 0)
      }
    } else if (this.type === 'fast') {
      // 速度参照：普通病毒，同尺寸、并排左侧、与本体同一起跑线（y 取本体当前值，
      // 于是每轮刷新后两者都从同一条线出发，"同起点"这个前提由构造保证）。
      add('normal', DEMO_FAST_REF_R,
        this.W * 0.5 - DEMO_FAST_REF_DX * 0.5,
        this.v.y, 9999)
    } else if (this.type === 'healer') {
      // 治疗对象：左右各一只**未满血**的普通病毒（站位与血量比例见 DEMO_HEAL_ALLY_*）。
      // 它们是这个演示里唯一能"变好"的东西——不可被击，所以血弧只会涨、不会掉，
      // 一格一格变长就是"治愈"本身；游戏里那个青色 '+' 飘字同步飘在它们头上。
      for (const side of [-1, 1]) {
        add('normal', DEMO_HEAL_ALLY_R,
          this.W * 0.5 + side * DEMO_HEAL_ALLY_DX,
          this.H * DEMO_HEAL_ALLY_Y_RATIO, DEMO_HEAL_ALLY_HP, DEMO_HEAL_ALLY_HP_RATIO)
      }
    }
  }

  // 绑定 canvas 节点（小程序 type="2d" canvas 自带 requestAnimationFrame）
  bindCanvas(canvas: WechatMiniprogram.Canvas) {
    this.canvas = canvas
  }

  start() {
    if (this.running) return
    this.running = true
    this.startAt = Date.now()
    this.simT = 0
    const step = () => {
      if (!this.running) return
      const elapsed = Date.now() - this.startAt
      // dt 是「相邻两帧的间隔(ms)」，必须独立累计；
      // 直接拿 elapsed 相减会在首帧得到一整段已流逝时间，导致病毒瞬间飞出画面。
      const dt = Math.min(48, elapsed - this.simT)
      this.simT = elapsed
      this.update(elapsed, dt)
      this.draw(elapsed)
      this.rafId = this.requestFrame(step)
    }
    this.rafId = this.requestFrame(step)
  }

  stop() {
    this.running = false
    if (this.canvas && typeof this.canvas.cancelAnimationFrame === 'function') {
      this.canvas.cancelAnimationFrame(this.rafId)
    }
  }

  private requestFrame(cb: () => void): number {
    if (this.canvas && typeof this.canvas.requestAnimationFrame === 'function') {
      return this.canvas.requestAnimationFrame(cb)
    }
    // 兜底（无 canvas rAF 时用定时器，约 60fps）
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return (globalThis as any).setTimeout(cb, 16)
  }

  // ================= 行为层 =================

  // 约定：dt 单位是 **毫秒**；所有速度常量（v.speed / 手写速度值）单位是 **px/s**。
  //       因此位移公式一律为 速度 * (dt / 1000)，禁止再乘手写系数。
  private update(t: number, dt: number) {
    const ds = dt / 1000 // 本帧秒数
    this.nowMs = t
    this.updateFire(ds)

    // 病毒已击破：继续推进子弹/子体/云/特效，等子体也清空 + 停顿满再刷新
    if (this.v.dead) {
      if (this.deadAt < 0) this.deadAt = t
      this.updateBullets(ds)
      this.updateChildren(ds)
      this.updateClouds(t)
      this.fx.update(ds)
      // 分裂子体还没打完：延长演示时间，让玩家看清子体
      const waitingChildren = this.children.length > 0
      // 云还在：不能刷新。孢子死后那朵**更大的**死亡云本身就是演示内容，
      // 提前刷新会把它连同位置一起抹掉（刷新会把病毒挪到新的 x）。
      // 这段"没有目标"的空窗也不会冷场——updateFire 在无目标时不开火，
      // 屏幕上是"一朵大绿云静静淡出"，正是「子弹坟场」的收束镜头。
      const waitingCloud = this.clouds.length > 0
      if (!waitingChildren && !waitingCloud && t - this.deadAt >= DEMO_RESPAWN_MS) this.respawn()
      return
    }

    this.moveVirus(t, dt, ds)
    this.updateBullets(ds)
    this.updateChildren(ds)
    this.updateClouds(t)
    this.fx.update(ds)
  }

  // 孢子云过期清理（与 world.ts:1512 的 `clouds.filter(c => c.until > now)` 同构）
  private updateClouds(t: number) {
    if (!this.clouds.length) return
    this.clouds = this.clouds.filter(c => c.until > t)
  }

  // ---- 飞机开火：照抄 world.ts 主武器口径（弹速/扇形/冷却结构）----
  private updateFire(ds: number) {
    this.fireTimer -= ds * 1000
    if (this.fireTimer > 0) return
    // 没有可打的目标就不开火，避免子体清空后空放
    if (!this.anyTargetAlive()) return
    this.fireTimer = DEMO_FIRE_MS
    for (let i = 0; i < DEMO_BULLETS; i++) {
      const offset = (i - (DEMO_BULLETS - 1) / 2) * 0.09
      this.bullets.push({
        x: this.ship.x, y: this.ship.y - PLAYER_R - 4,
        vx: Math.sin(offset) * DEMO_BULLET_SPEED,
        vy: -Math.cos(offset) * DEMO_BULLET_SPEED,
        r: DEMO_BULLET_R, dmg: DEMO_DMG,
        homing: false, aoe: 0, source: 'main',
      })
    }
  }

  // 还有活着的打击目标吗（本体未死未蓄力，或存在存活子体）
  private anyTargetAlive(): boolean {
    if (!this.v.dead && !this.v.priming) return true
    for (const c of this.children) if (!c.dead) return true
    return false
  }

  // ---- 子弹推进 + 与病毒/子体的圆形命中判定（取最先命中者）----
  private updateBullets(ds: number) {
    const keep: Bullet[] = []
    for (const b of this.bullets) {
      b.x += b.vx * ds
      b.y += b.vy * ds
      // 出界即回收
      if (b.y < -20 || b.y > this.H + 20 || b.x < -20 || b.x > this.W + 20) continue
      // 孢子云吞弹：云的判定**优先于病毒命中**（照抄 combatFlow.ts:104-118 —— 游戏里
      // 云就是在子弹循环最开头判的）。这是 spore 演示的核心：子弹飞进绿雾就消失。
      if (this.cloudEats(b.x, b.y)) {
        this.fx.pushParticle({ x: b.x, y: b.y, vx: 0, vy: 20, r: 2.5, color: '#7cb342', ttl: 0.25 })
        continue
      }
      // 命中优先级：本体 → 子体（本体活着时子体还不存在，故顺序天然正确）
      const target = this.pickHitTarget(b.x, b.y)
      if (target) {
        // 偏转扇区：入射角落在旋转扇区内 → 整发无效，只飘「偏转」（照抄 W:1120-1126）。
        // 格挡**不出命中火花**——游戏里那发子弹是直接消失的，这里保持一致。
        if (this.reflectorBlocks(target, b.x, b.y)) {
          this.fx.addText(target.x, target.y - target.r - 6, '偏转', '#90a4ae')
          continue
        }
        this.hitVirus(target, b.dmg)
        this.fx.boom(b.x, b.y, b.color || '#ffe66d', 4)
        continue
      }
      keep.push(b)
    }
    this.bullets = keep
  }

  // 子弹是否落在某朵孢子云里（圆的判据照抄 combatFlow.ts:106-113）
  private cloudEats(x: number, y: number): boolean {
    for (const c of this.clouds) {
      const dx = x - c.x
      const dy = y - c.y
      if (dx * dx + dy * dy < c.r * c.r) return true
    }
    return false
  }

  // ---- 偏转扇区判定：照抄 world.ts:831-836 ----
  // 扇区朝向 = phaseTimer × 1.25 rad/s（随时间旋转），半张角 0.75 rad。
  // 入射角差用 atan2(sin, cos) 归一化到 (−π, π]，避免跨 ±π 边界时误判
  // （比如入射角 3.1、扇区角 −3.1，实际只差 0.08，直接相减却会得到 6.2）。
  private reflectorBlocks(target: Virus, px: number, py: number): boolean {
    if (target.type !== 'reflector') return false
    const impactAngle = Math.atan2(py - target.y, px - target.x)
    const sectorAngle = target.phaseTimer * DEMO_REFLECT_ANG_SPEED
    const delta = Math.atan2(
      Math.sin(impactAngle - sectorAngle),
      Math.cos(impactAngle - sectorAngle),
    )
    return Math.abs(delta) <= DEMO_REFLECT_HALF
  }

  // 找出子弹当前重叠的病毒（本体优先，其次子体）；病毒带刺，判定半径放宽 6px
  private pickHitTarget(x: number, y: number): Virus | null {
    const main = this.v
    if (!main.dead && !main.priming) {
      const r = main.r + 6
      const dx = x - main.x, dy = y - main.y
      if (dx * dx + dy * dy <= r * r) return main
    }
    for (const c of this.children) {
      if (c.dead) continue
      const r = c.r + 6
      const dx = x - c.x, dy = y - c.y
      if (dx * dx + dy * dy <= r * r) return c
    }
    return null
  }

  // ---- 结算一次命中：盾期格挡 → 否则扣血；归零则蓄力或击破 ----
  private hitVirus(target: Virus, dmg: number) {
    if (target.dead || target.priming) return
    // 护盾期：全伤害格挡（照抄 world.ts:1114-1119 的 shieldBlocked 分支）。
    // 这是 shield 演示的核心——子弹打在盾上只出"格挡"火花，不掉血。
    if (target.shieldOn) {
      this.fx.boom(target.x, target.y - target.r - 4, '#dfe4ff', 3)
      return
    }
    target.hp -= dmg
    if (target.hp > 0) return
    target.hp = 0
    // 爆炸病毒：先蓄力预警（与游戏内一致），蓄力结束才自爆
    if (target.type === 'explode') {
      target.priming = true
      target.primeTimer = 0.8
      return
    }
    this.killVirus(target)
  }

  // ---- 病毒被击破：真实爆炸粒子 + 类型专属亡语 ----
  // 注意本方法对「本体」与「分裂子体」都适用：子体死亡只爆粒子，不再继续分裂。
  private killVirus(target: Virus) {
    target.dead = true
    // 与 world.ts:1261 killVirus 同源：爆散粒子用本体色，普通个体 12 颗
    this.fx.boom(target.x, target.y, VIRUS_DEFS[target.type].color, 12)

    if (target !== this.v) return // 子体：到此为止，不再递归分裂

    // ---------- 以下仅本体 ----------
    if (target.type === 'split') {
      this.spawnSplitChildren(target)
    } else if (target.type === 'spore') {
      // 死亡云：半径 = max(半径地板 54, 本体半径 × 2)（world.ts:1337-1343）。
      // 普通 t3（r=42）→ 84，**是主动云（42）的两倍**——"死后反而铺得更开"
      // 就是这个类型最好认的特征。与主动云**并存**（手册 §3.2.17），故此处不去重。
      this.clouds.push({
        x: target.x,
        y: target.y,
        r: Math.max(SPORE_CLOUD_R, Math.round(target.r * SPORE_CLOUD_RANK_R_MUL[target.rank])),
        until: this.nowMs + SPORE_CLOUD_TTL_RANK[target.rank],
      })
    }
  }

  // ---- 分裂：生成 DEMO_SPLIT_COUNT 个子体，半径严格降 1 档、血量按 1.5 倍均分 ----
  // 口径照抄 world.ts:1294-1330：childHp = floor(maxHp × 1.5 / splitCount)，
  // childR 由 virusRadiusForTier(tier-1) 给出（这里简化为 × 0.72，与档差同向递减）。
  // 关键约束：子体的横向偏移必须**收窄**（这里 sep 只用 childR*1.05）。
  // 子弹是垂直向上的窄扇形，若按游戏内的 sep=childR*1.8 分列左右，子体会跑到
  // 弹道覆盖范围之外，演示就变成"永远打不完"。演示优先保证可击性。
  private spawnSplitChildren(parent: Virus) {
    if (parent.splitLevel <= 1) return // 已到最深一层，不再分裂
    const childR = Math.max(14, Math.round(parent.r * 0.72))
    const childHp = Math.max(DEMO_DMG, Math.floor(parent.maxHp * 1.5 / DEMO_SPLIT_COUNT))
    const sep = childR * 1.05 // 收窄间距：既看得清是两只，又都在弹道覆盖内
    for (let i = 0; i < DEMO_SPLIT_COUNT; i++) {
      // 两个子体左右分列；多于两个时按圆周均匀铺开
      const angle = DEMO_SPLIT_COUNT === 2
        ? (i === 0 ? Math.PI : 0)
        : (-Math.PI / 2 + i * Math.PI * 2 / DEMO_SPLIT_COUNT)
      const cx = parent.x + Math.cos(angle) * sep
      const cy = parent.y + Math.sin(angle) * sep
      this.children.push(makeVirus(parent.type, this.W, this.H, {
        hp: childHp,
        r: childR,
        splitLevel: parent.splitLevel - 1,
        x: Math.max(childR + 2, Math.min(this.W - childR - 2, cx)),
        y: Math.max(childR + 2, cy),
      }))
    }
    this.fx.boom(parent.x, parent.y, '#b565d8', 18)
  }

  // ---- 通用子体生成：分裂子体 / 蝌蚪子代 / 召唤复制体共用同一套数组 ----
  // 三者都走 this.children，于是「渲染（renderVirus* 三件套）/ 命中判定 / 击破 /
  // 出界清理 / 延迟刷新」全部自动复用，不必各写一份。
  // splitLevel 一律给 1：子体不再二次分裂（killVirus 也已对子体提前 return）。
  private spawnChild(type: VirusType, x: number, y: number, hp: number, r: number) {
    this.children.push(makeVirus(type, this.W, this.H, {
      hp,
      r,
      splitLevel: 1,
      x: Math.max(r + 2, Math.min(this.W - r - 2, x)),
      y: Math.max(r + 2, y),
    }))
  }

  // ---- 分裂子体的下坠与击破清理（子体只做基础下移，不再跑各类型技能）----
  private updateChildren(ds: number) {
    const keep: Virus[] = []
    const cx = this.W * 0.5
    for (const c of this.children) {
      if (c.dead) continue
      c.y += c.speed * ds * 0.45
      // 子体也推进相位：render.ts 里 fan 叶片 / reflector 偏转扇区 / shield 六边形 /
      // frost 霜刺都是靠 phaseTimer 转的。召唤病毒能召出这几种，不推进就是"死模型"。
      c.phaseTimer += ds
      // 轻微向中线收拢：子弹是垂直窄扇形，子体飘到两侧边缘就打不到了，
      // 收拢能让"分裂后逐个清掉"的过程在演示里完整走完。
      c.x += (cx - c.x) * Math.min(1, ds * 0.8)
      // 子体飘出画面即回收，避免无限堆积
      if (c.y > this.H + c.r) continue
      keep.push(c)
    }
    this.children = keep
  }

  // ---- 中型病毒推挤波：口径照抄 virusBehavior.ts:54-71 ----
  // 循环体遍历的是 world.viruses —— **只推其他病毒、不推玩家机体**，
  // 这就是图鉴描述写"只推病毒，不会推动你的机体"的依据。
  // push = 155 × (v.r / VIRUS_BASE_RADIUS) × (1 − d / range)，离得越近推得越远。
  private pushWave() {
    const v = this.v
    const range = DEMO_MID_PUSH_RANGE
    // 冲击环（与游戏内同一视觉：起始 r=20，扩散到 range）
    this.fx.rings.push({
      x: v.x, y: v.y, r: 20, maxR: range,
      ttl: 0.55, maxTtl: 0.55, color: VIRUS_DEFS.mid.color,
    })
    for (const c of this.companions) {
      const ox = c.x - v.x
      const oy = c.y - v.y
      const d = Math.hypot(ox, oy) || 1
      if (d >= range) continue
      const push = 155 * (v.r / VIRUS_BASE_RADIUS) * (1 - d / range)
      c.vx += (ox / d) * push
      c.vy += (oy / d) * push
    }
  }

  // ---- 配合单位的位移 ----
  // 只有 mid 的陪练会受外力（推挤波），vampire / devourer 的是真·静态道具
  // （初速度恒为 0，走完这套公式仍旧停在站位上，故几者共用一套即可）。
  // fast 的参照体不走这里——它由 fast 分支专门驱动（要与本体各自独立换屏，
  // 走回位弹簧会被拽住，套圈效果就没了）。
  // 游戏内推力是**持续速度**（`other.vx += push` 后位移 = vx×dt，根本没有衰减），
  // 所以一次推开就是几十像素的实打实位移。演示这里的阻尼/回位弹簧刻意调弱
  // （阻尼 0.5、弹簧 0.35/s，被推开的位移能停留约 2s），否则推力被立刻吃掉、
  // 只剩"抖一下"——那正是用户反馈"看不到推开效果"的原因。
  private updateCompanions(ds: number) {
    for (let i = 0; i < this.companions.length; i++) {
      const c = this.companions[i]
      const home = this.companionHome[i]
      if (!home) continue
      c.x += c.vx * ds
      c.y += c.vy * ds
      const damp = Math.pow(0.5, ds)
      c.vx *= damp
      c.vy *= damp
      // 缓慢收回原位，让下一轮推挤波重新可见
      c.x += (home.x - c.x) * Math.min(1, ds * 0.35)
      c.y += (home.y - c.y) * Math.min(1, ds * 0.35)
      // 限制在画面内
      c.x = Math.max(c.r + 2, Math.min(this.W - c.r - 2, c.x))
      c.y = Math.max(c.r + 2, Math.min(this.H - c.r - 2, c.y))
    }
  }

  // ---- 刷新病毒，循环演示 ----
  private respawn() {
    const type = this.type
    this.v = makeVirus(type, this.W, this.H)
    this.v.y = this.H * 0.2
    this.v.x = this.W * (0.35 + Math.random() * 0.3)
    this.children = []
    this.bullets = []
    // 云不需要主动清：刷新条件里已经等了 `clouds.length === 0`，走到这里必然是空的。
    // 留着这行只是防御——万一以后改了刷新条件，至少不会把上一轮的云留在新位置。
    this.clouds = []
    this.deadAt = -1
    this.fireTimer = DEMO_FIRE_MS
    // 冻结态必须随刷新清零：否则上一轮临终那一冻会顺着 nowMs 延续到新病毒身上
    this.freezeUntil = 0
    this.frostPhase = 0
    // 重置技能时钟：新一轮同样在开局 0.5s 就放技能
    this.armCycle()
    // 配合单位也要重建：mid 的被推飞了、vampire 的供体被吸干了、devourer 的猎物被转化了
    this.spawnCompanions()
  }

  // ---- 按类型分派的移动/技能行为 ----
  private moveVirus(t: number, dt: number, ds: number) {
    const v = this.v
    const W = this.W
    const H = this.H
    const secs = t / 1000
    // 到场缓动：入场后 0.6s 内从上方滑入标准位置，避免开场突变
    const ease = Math.min(1, secs / 0.6)

    // 爆炸病毒蓄力：停住不动，蓄力结束自爆并击破
    if (v.priming) {
      v.primeTimer -= ds
      if (v.primeTimer <= 0) {
        v.priming = false
        this.fx.boom(v.x, v.y, '#ff9248', 24)
        this.fx.rings.push({
          x: v.x, y: v.y, r: 10, maxR: explodeRange(v.r, v.rank),
          ttl: 0.3, maxTtl: 0.3, color: '#ff9248',
        })
        this.killVirus(v)
      }
      return
    }

    // 技能时钟每帧只推进一次，各分支共用：
    //   - 离散型（推挤/繁殖/召唤/传送/横扫/吸血/吞噬）用 fired 判定「本帧刚到释放点」
    //   - 连续型（护盾窗）直接用 cycleMs 落在哪个区间
    // canCastSkill 只在 vampire / devourer 会返回 false（场上没有可作用的对象）。
    const fired = this.tickCycle(dt, this.canCastSkill())

    switch (this.type) {
      case 'normal': {
        // 本体匀速下移；乘 0.45 是图鉴缩小画面的观感系数（非单位换算）
        v.y += v.speed * ds * 0.45
        if (v.y > H + v.r) { v.y = -v.r; v.x = W * (0.35 + Math.random() * 0.3) }
        break
      }
      case 'fast': {
        // 速度对照：本体（132px/s）与并排的普通病毒（56px/s）从上往下同线落。
        // x 每帧钉死成并排——并排关系就是这个演示的信息载体，不能被随机 x 打散。
        // 两者各自独立换屏：参照体慢、回顶部晚，于是本体每跑完一圈都能从它旁边
        // 再超一次（套圈），速度差不需要任何文字解释。
        const ref = this.companions[0]
        v.x = W * 0.5 + DEMO_FAST_REF_DX * 0.5
        v.y += v.speed * ds * 0.45
        if (ref) {
          ref.x = W * 0.5 - DEMO_FAST_REF_DX * 0.5
          ref.y += VIRUS_DEFS.normal.speed * ds * 0.45
          if (ref.y > H + ref.r) ref.y = -ref.r
        }
        if (v.y > H + v.r) v.y = -v.r
        break
      }
      case 'track': {
        // 飞机左右游走；病毒朝飞机追击（凸显"锁定追踪"）
        this.ship.x = W * 0.5 + Math.sin(secs * 0.9) * W * 0.28
        this.ship.y = H * SHIP_TRACK_Y_RATIO + Math.sin(secs * 1.5) * H * 0.04
        const dx = this.ship.x - v.x
        const dy = this.ship.y - v.y
        const d = Math.hypot(dx, dy) || 1
        v.vx = (dx / d) * v.speed
        v.vy = (dy / d) * v.speed
        v.x += v.vx * ds * 0.85
        v.y += v.vy * ds * 0.85
        if (d < v.r + PLAYER_R + 10) {
          // 追上了：从上方重新出现，循环演示
          v.x = W * (0.25 + Math.random() * 0.5)
          v.y = -v.r
        }
        break
      }
      case 'mid': {
        // 悬停中位；技能时钟每轮触发一次推挤波（首放在演示开始 0.5s）。
        // 真实语义见 pushWave()：对 240px 内**所有其他病毒**给予推出位移 ——
        // 因此场上必须有第二只病毒（左右陪练）才看得到「推开」。
        v.y += (H * 0.42 - v.y) * Math.min(1, ds * 3.5)
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
        if (fired) this.pushWave()
        this.updateCompanions(ds)
        break
      }
      case 'shield': {
        // 盾：周期 6.5s（0.65 tell + 2.5 active + 0.35 recover + 3 cd，手册 §3.2.8）
        // active 相 shieldOn = 全伤害格挡（纯免疫窗，无弱点扇区）
        const sk = this.skill!
        v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5) * ease
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5) * ease
        v.shieldOn = this.cycleMs >= sk.cast && this.cycleMs < sk.cast + sk.dur
        break
      }
      case 'slow': {
        // 减速脉冲：周期 4.25s（0.6 tell → active 放一个范围环，手册 §3.2.4）
        v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5) * ease
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5) * ease
        if (fired) {
          this.fx.rings.push({
            x: v.x, y: v.y, r: 20, maxR: 240,
            ttl: 0.4, maxTtl: 0.4, color: VIRUS_DEFS.slow.color,
          })
        }
        break
      }
      case 'fan': {
        // 弧线横扫：0.9s 预警锁定玩家角 → 沿该角以弧线高速扫过（手册 §3.2.6）
        // 普通档单段扫掠（扫角 0.34rad）；精英+ 才是两段，演示取普通档。
        const sk = this.skill!
        if (this.cycleMs < sk.cast) {
          v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5) * ease
          v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
          // 预警期实时盯人：锁角每帧刷新，扫出去的方向就是"预警时你在哪"
          this.fanLock = Math.atan2(this.ship.y - v.y, this.ship.x - v.x)
        } else if (this.cycleMs < sk.cast + sk.dur) {
          const prog = Math.min(1, (this.cycleMs - sk.cast) / sk.dur)
          const sweepAngle = this.fanLock + 0.34 * prog
          const speed = VIRUS_DEFS.fast.speed * 1.24
          v.x += Math.cos(sweepAngle) * speed * ds
          v.y += Math.sin(sweepAngle) * speed * ds
          // 扫到飞机跟前就收住：绕到飞机背后就再也打不到了（子弹只向上飞）
          if (v.y > this.ship.y - v.r) v.y = this.ship.y - v.r
          v.x = Math.max(v.r, Math.min(W - v.r, v.x))
        } else {
          v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5)
          v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
        }
        break
      }
      case 'tadpole': {
        // 繁殖：周期 3.2s（0.55 tell → active 产仔，手册 §3.2.10）
        // 普通档 1 只；子体血量 = 本体 ×0.2、半径 = 本体 ×0.5（config 同源常量）
        v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5) * ease
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5) * ease
        if (fired) {
          const childR = Math.max(14, Math.round(v.r * TADPOLE_CHILD_SIZE_RATIO))
          const childHp = Math.max(DEMO_DMG, Math.round(v.maxHp * TADPOLE_CHILD_HP))
          this.spawnChild('normal', v.x, v.y + v.r + 4, childHp, childR)
          this.fx.addText(v.x, v.y - v.r - 6, '繁殖×1', VIRUS_DEFS.tadpole.color)
        }
        break
      }
      case 'summoner': {
        // 召唤：首放 0.5s（游戏内 2s），之后固定 10s（手册 §3.2.15）
        // 从除 normal / summoner 之外的 19 种里随机取一，血量 = 自身 maxHp ×0.5
        v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5) * ease
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5) * ease
        if (fired) {
          const pool = (Object.keys(VIRUS_DEFS) as VirusType[])
            .filter(t => t !== 'normal' && t !== 'summoner')
          const childType = pool[Math.floor(Math.random() * pool.length)]
          const childHp = Math.max(DEMO_DMG, Math.round(v.maxHp * SUMMONER_CHILD_HP))
          this.spawnChild(childType, v.x, v.y + v.r + 6, childHp, v.r)
          this.fx.rings.push({
            x: v.x, y: v.y, r: v.r, maxR: v.r + 24,
            ttl: 0.3, maxTtl: 0.3, color: VIRUS_DEFS.summoner.color,
          })
          this.fx.addText(v.x, v.y - v.r - 8, '召唤×1', VIRUS_DEFS.summoner.color)
        }
        break
      }
      case 'ghost': {
        // 瞬移贴脸：周期 7.15s（0.7 tell → 传送到玩家稍上方 → 朝玩家高速位移，
        // fast×1.02，手册 §3.2.16）。预警阶段就把落点算好并画出来（见 drawExtras）。
        const sk = this.skill!
        if (this.cycleMs < sk.cast) {
          v.y += (H * 0.18 - v.y) * Math.min(1, ds * 4)
          v.x += (W * 0.5 - v.x) * Math.min(1, ds * 4)
          // 落点：玩家正上方偏一侧，避免和飞机完全重叠看不清
          const side = Math.random() < 0.5 ? -1 : 1
          this.ghostTargetX = Math.max(v.r + 4, Math.min(W - v.r - 4, this.ship.x + side * v.r * 1.2))
          this.ghostTargetY = Math.max(v.r + 4, this.ship.y - v.r * 1.9)
        } else if (this.cycleMs < sk.cast + sk.dur) {
          if (fired) {
            // active 瞬间：先落位、再朝玩家给速度（与 virusBehavior V:347-353 同序）
            v.x = this.ghostTargetX
            v.y = this.ghostTargetY
            this.fx.boom(v.x, v.y, VIRUS_DEFS.ghost.color, 14)
            const ambush = VIRUS_DEFS.fast.speed * 1.02
            const gdx = this.ship.x - v.x
            const gdy = this.ship.y - v.y
            const gd = Math.hypot(gdx, gdy) || 1
            v.vx = (gdx / gd) * ambush
            v.vy = (gdy / gd) * ambush
          }
          v.x += v.vx * ds
          v.y += v.vy * ds
          // 贴到飞机跟前就停住（绕到飞机背后，子弹就够不着了）
          if (v.y > this.ship.y - v.r) v.y = this.ship.y - v.r
          v.x = Math.max(v.r, Math.min(W - v.r, v.x))
        } else {
          // 撤离用更缓的收敛（k=1.6）：贴脸位离待机位 84px，若沿用 k=4 会以
          // 336px/s 瞬间弹回，等于把"瞬移"又演了一遍，反而看不清落点。
          v.y += (H * 0.18 - v.y) * Math.min(1, ds * 1.6)
        }
        break
      }
      case 'charger': {
        // 冲锋：周期 8.95s（0.6 tell → 随机方向冲出，手册 §3.2.18）
        // 演示把官方 3.0s 的冲刺压到 0.7s：264px/s × 3s = 792px，会飞出小窗三次。
        // 冲锋终点必须停在飞机**上方**——若冲到飞机下方，子弹只向上飞就再也打不死它。
        const sk = this.skill!
        if (this.cycleMs < sk.cast) {
          v.y += (H * 0.18 - v.y) * Math.min(1, ds * 4)   // 回位待机
        } else if (this.cycleMs < sk.cast + sk.dur) {
          v.y += 264 * ds                                  // 向下冲锋（CHARGER_DASH_SPEED）
          const stopY = this.ship.y - v.r - 10             // 停在飞机上方，保持可击
          if (v.y > stopY) v.y = stopY
        } else {
          // 撤离同样放缓（k=1.6）：冲锋速度 264px/s，若用 k=4 回位会到 296px/s，
          // 看着像"冲上去又原速弹回来"；放缓后才有"突进 → 收势"的节奏差。
          v.y += (H * 0.18 - v.y) * Math.min(1, ds * 1.6)   // 回到上方待机位
        }
        break
      }
      case 'reflector': {
        // 被动型：**没有主动技能**（手册 §5「无主动技能」），所以这里不判 fired。
        // 它唯一的机制就是那面常驻旋转的偏转扇区，而扇区朝向由 phaseTimer 决定
        // （render.ts:1591 画、world.ts:833 判）——不推进 phaseTimer，扇区就锁死不动，
        // 这个类型的技能等于不存在。这正是用户反馈的「偏转扇区不能转」：
        // 一是相位从没被累加，二是原来 5 发血不到 1 秒就死、转也看不见。
        v.phaseTimer += ds
        v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5) * ease
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5) * ease
        break
      }
      case 'spore': {
        // 孢子：周期 9.75s（0.6 tell + 0.8 dur + 0.35 rec + 普通 cd 8，手册 §3.2.17）。
        // telegraph 阶段画预警圈（见 drawExtras），到点在本体中心放一朵 r = 本体半径的
        // 吞弹云（virusBehavior.ts:347-352）；死亡云在 killVirus 里另加一朵更大的。
        //
        // 为什么这里的收敛比别的悬停类快（k=10 而非 3.5）+ 到位吸附：
        // 云是**静态**实体（游戏内 `clouds.push({x: v.x, y: v.y, ...})` 之后就不再跟随），
        // 而命中圈是 r + 6 = 48、云只有 r = 42 —— 云天生比命中圈小一圈。本体若还在滑，
        // 云就与本体错开 δ，于是"能打到但没被云盖住"的死角从 6px 拓宽成 6+δ。
        // 子弹每帧走 620/60 = 10.3px，一旦这个死角宽于它，**每一发都会从这个角穿进去**，
        // 云等于形同虚设（实测 δ=7px 时吞弹 0 发、病毒 1.58s 就被打死）。
        // 游戏里本体在持续下落、玩家在走位，这个角由运动随机化、不会长期对齐；
        // 演示里两者全静止，它就会变成一个固定的必然破口。所以让本体在施法（0.5s）前
        // 就严格落到悬停点。吸附掉的是入场缓动的尾巴，不是任何机制。
        const homeX = W * 0.5
        const homeY = H * 0.4
        v.y += (homeY - v.y) * Math.min(1, ds * 10)
        v.x += (homeX - v.x) * Math.min(1, ds * 10)
        if (Math.abs(homeY - v.y) < 0.6) v.y = homeY
        if (Math.abs(homeX - v.x) < 0.6) v.x = homeX
        if (fired) {
          this.clouds.push({
            x: v.x,
            y: v.y,
            r: Math.max(DEMO_SPORE_MIN_R, Math.round(v.r)),
            until: this.nowMs + SPORE_CLOUD_TTL_RANK[v.rank],
          })
          // 与 virusBehavior.ts:352 同源：放出瞬间的扩散环（r → 2r，0.3s）
          this.fx.rings.push({
            x: v.x, y: v.y, r: v.r, maxR: v.r * 2,
            ttl: 0.3, maxTtl: 0.3, color: '#a5d6a7',
          })
        }
        break
      }
      case 'vampire': {
        // 吸血：周期 0.5s（0.1 tell + 0.1 active + 0.05 rec + 0.25 cd，手册 §3.2.12）。
        // 释放条件 = 自身有伤 且 170px 内存在可吸的供体（world.ts:814 hasAbilityTarget）。
        // 这就是它"越打越硬"的来源：飞机每 300ms 齐射 2 发共 6 点（≈10 点/0.5s），
        // 它每拍回 ceil(5%maxHp)——血条呈现"掉一段、弹回来一点"的锯齿，
        // 那正是这个技能唯一可见的表达。
        // 供体站位于右侧（见 spawnCompanions），血池吸干后自愈停摆，演示自然收尾。
        v.y += (H * 0.42 - v.y) * Math.min(1, ds * 3.5)
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
        this.updateCompanions(ds)
        if (fired) this.drain()
        break
      }
      case 'devourer': {
        // 吞噬：周期 2s（0+0.25+0.35+1.4，手册 §3.2.13）。cast=0 → 到点即刻释放。
        // 把自身半径+100px 内最近的合法猎物"转化"成同类（保留存活、血量不回）。
        // 普通档没有体型成长/进化（那是精英+ 的份额，见 virusBehavior.ts:281），
        // 所以演示不出现"进化!"飘字——这不是漏演，是衔级口径如此。
        v.y += (H * 0.42 - v.y) * Math.min(1, ds * 3.5)
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
        this.updateCompanions(ds)
        if (fired) this.devour()
        break
      }
      case 'healer': {
        // 周期 3.4s（0.55 tell + 0.5 dur + 0.35 rec + cd 2.0，手册 §5）。两个机制：
        //   1. **被动再生**（virusBehavior.ts:155-161）：每帧按自身 maxHp × 10% × ds
        //      回涨。这条没有任何视觉，但它正是血条"掉得比同血量病毒慢"的原因，
        //      也是这个类型血量必须按对数反推、不能按"能撑几发"给的根源。
        //   2. **群体治疗**（virusBehavior.ts:163-174）：active 相给 180px 内每个未满血
        //      的其他病毒补 8% maxHp，各自飘一个青色 '+'。
        // 释放前置 = 场上有血量 < 75% 的盟友（canCastSkill → world.ts:813），
        // 所以伤员必须**带伤上场**；它们不可被击，于是血量单调上涨、绝不会被打回去。
        v.y += (H * 0.42 - v.y) * Math.min(1, ds * 3.5)
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
        // 被动再生：上限仍是 maxHp（Math.min 与游戏内一致，不外溢）
        if (v.hp < v.maxHp) v.hp = Math.min(v.maxHp, v.hp + v.maxHp * DEMO_SELF_REGEN * ds)
        this.updateCompanions(ds)
        if (fired) this.healAllies()
        break
      }
      case 'frost': {
        // 周期 4.55s（0.75 tell + 0.45 dur + 0.35 rec + cd 3，手册 §5），范围 175px。
        // 到点**冻结玩家 2.2s**（virusBehavior.ts:384-391）：推一圈霜环 + 在飞机头顶
        // 飘「冻结!」。冻结在游戏里是"移动向量归零"（world.ts:423），本身没有专属视觉，
        // 所以演示让飞机常态左右游走，冻结那 2.2s 它整个定住——「不能移动」这条机制
        // 才成为看得见的事实（游走的性质见 DEMO_FROST_DRIFT_* 处注释，与 track 同源）。
        const frozen = this.nowMs < this.freezeUntil
        v.y += (H * 0.42 - v.y) * Math.min(1, ds * 3.5)
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
        if (!frozen) {
          this.frostPhase += ds * DEMO_FROST_DRIFT_OMEGA
          this.ship.x = W * 0.5 + Math.sin(this.frostPhase) * W * DEMO_FROST_DRIFT_AMP
        }
        if (fired) {
          // 施法点的距离判定：游戏里 hasAbilityTarget（world.ts:820）决定技能要不要
          // 启动、virusBehavior.ts:385 再判一次"够不够得着"。两处都有，这里照抄。
          const tp = this.ship
          if (Math.hypot(tp.x - v.x, tp.y - v.y) < DEMO_FROST_RANGE) {
            this.freezeUntil = this.nowMs + DEMO_FROST_FREEZE_MS
            this.fx.rings.push({
              x: v.x, y: v.y, r: 20, maxR: DEMO_FROST_RANGE,
              ttl: 0.4, maxTtl: 0.4, color: '#4fc3f7',
            })
            this.fx.addText(tp.x, tp.y - 30, '冻结!', '#4fc3f7')
          }
        }
        break
      }
      case 'explode': {
        // 蓄力前：同普通病毒缓慢下移；靠近飞机前不主动追
        v.y += v.speed * ds * 0.35
        if (v.y > H * 0.42) v.y = H * 0.42
        break
      }
      case 'berserk': {
        // 阈值型（virusAbilities.ts:124 / virusBehavior.ts:412-428）：跌破 50% 血
        // 立刻狂暴——**没有蓄力硬直**（BERSERK_RAGE_TELEGRAPH_MS = 0），速度从原生
        // 42px/s 直接跳到 BERSERK_RAGE_SPEED = 224px/s（快速病毒 ×1.7 = 5.3 倍）。
        // 这就是本类型唯一要演的东西：一次「慢 → 快」的状态切换。红色脉动不用手写——
        // render.ts:1603 只判 `v.hp < v.maxHp / 2`，复用 renderVirusFeature 就自动出现。
        //
        // 游戏里这段还会推一个冲击环，但条件是 BERSERK_RAGE_TELEGRAPH_MS > 0
        // （virusBehavior.ts:416）——2026-09-16 定稿成 0 之后游戏里也不推环，
        // 演示同样不推，这不是漏演。精英+ 的主动爆发（每 4s、1.5s 内提速）也不演：
        // 图鉴演示统一取普通档，那是精英+ 的份额（同 devourer 的生长/进化，
        // 「不是漏演，是衔级口径如此」）。且普通档该档位值 160px/s 本就 < 224px/s，
        // 被 Math.max 吞掉，游戏里普通档同样看不出这次爆发。
        const raging = v.hp < v.maxHp / 2
        if (raging && !v.alerted) {
          v.alerted = true
          v.actionTimer = this.nowMs + BERSERK_RAGE_TELEGRAPH_MS
          this.fx.addText(v.x, v.y - v.r - 10, '狂暴!', VIRUS_DEFS.berserk.color)
        }
        // 位移与 normal / fast 同构：绝对速度 × 0.45（图鉴缩略画面的观感系数，
        // 不是单位换算），抵达底端后从上端重新入场——照抄 world.ts:1090-1093
        // 「到达底端后直接从上端重新入场」。
        const berserkSpeed = raging && v.actionTimer <= this.nowMs
          ? BERSERK_RAGE_SPEED
          : v.speed
        v.y += berserkSpeed * ds * 0.45
        if (v.y > H + v.r) { v.y = -v.r; v.x = W * (0.35 + Math.random() * 0.3) }
        break
      }
      case 'magnet': {
        // 飞机被持续牵引向病毒（凸显引力源），靠得太近就复位
        v.y += (H * 0.4 - v.y) * Math.min(1, ds * 3.5)
        v.x += (W * 0.5 - v.x) * Math.min(1, ds * 3.5)
        const dx = v.x - this.ship.x
        const dy = v.y - this.ship.y
        const d = Math.hypot(dx, dy) || 1
        this.ship.x += (dx / d) * 95 * ds
        this.ship.y += (dy / d) * 95 * ds
        if (d < v.r + PLAYER_R + 12) {
          this.ship.x = W * (Math.random() < 0.5 ? 0.15 : 0.85)
          this.ship.y = H * SHIP_MAGNET_RESET_Y_RATIO
        }
        break
      }
      default: {
        v.y += v.speed * ds * 0.45
        if (v.y > H + v.r) { v.y = -v.r; v.x = W * (0.35 + Math.random() * 0.3) }
        break
      }
    }
  }

  // ================= 绘制层 =================

  // 绘制顺序与游戏内一致：背景 → 粒子/冲击环 → 飞机 → 子弹 → 病毒
  private draw(t: number) {
    const ctx = this.ctx
    const W = this.W
    const H = this.H
    try {
      ctx.fillStyle = '#0b1026'
      ctx.fillRect(0, 0, W, H)
      // 星空（FxPool 自带，与游戏同源）
      this.fx.renderStars(ctx)
      this.drawExtras()
      this.fx.renderParticles(ctx)
      this.fx.renderRings(ctx)
      renderPlayerShip({ now: t }, ctx, this.ship)
      this.drawBullets()
      // 配合单位：画在本体之下（mid 的推挤对象 / vampire 的供体 / devourer 的猎物）
      for (const c of this.companions) {
        renderVirusBody(ctx, c)
        renderVirusFeature(this.demoWorld(t), ctx, c)
        renderVirusEyes(ctx, c)
        // 配合单位的血弧：vampire 的供体要看得见"被抽了多少"（逐次**变短**），
        // healer 的伤员要看得见"被治了多少"（逐次**变长**），devourer 的猎物要看得见
        // "转化没回血"（血弧转化前后**一模一样长**，见 devour / DEMO_PREY_WOUND_RATIO）
        // ——机制的证据都是同一条血弧规则
        // （满血时无弧，与 render.ts:280-286 同源），没有额外加工。
        // mid / fast 的配合单位恒为满血，所以对全部类型无条件调用也不会有副作用
        // （满血时 drawHpArcFor 自己就 return 了）。
        this.drawHpArcFor(c)
      }
      // 分裂子体：与本体同一套绘制函数（特征/眼睛照画，子体带刺球一眼可辨）
      for (const c of this.children) {
        if (c.dead) continue
        renderVirusBody(ctx, c)
        renderVirusFeature(this.demoWorld(t), ctx, c)
        renderVirusEyes(ctx, c)
        this.drawHpArcFor(c)
      }
      if (!this.v.dead) {
        renderVirusBody(ctx, this.v)
        renderVirusFeature(this.demoWorld(t), ctx, this.v)
        renderVirusEyes(ctx, this.v)
        this.drawHpArcFor(this.v)
        this.drawShieldRing()
      }
      // 孢子云画在**最上层**——与游戏内顺序一致（render.ts 里云排在病毒/飞机/子弹之后）。
      // 半透明绿雾压在病毒身上，正是"自己被云罩住"这个观感的来源。
      this.drawClouds(t)
      // 飘字（偏转 / 转化! / 繁殖×1 / 吸血 ±N …）同样在最上层，与 render.ts:431 同序。
      // 注意：这一行以前是漏掉的，导致演示里所有 fx.addText 全是**隐形**的。
      this.fx.renderTexts(ctx)
    } catch (err) {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const anyGlobal = globalThis as any
      if (anyGlobal.console && anyGlobal.console.error) anyGlobal.console.error('[encyDemo] draw error', err)
      ctx.fillStyle = '#ff6b6b'
      ctx.font = '12px sans-serif'
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText('演示渲染异常', W / 2, H / 2)
    }
  }

  // 子弹：与 render.ts:374-397 的普通弹丸画法同源（圆 + 弹色）
  private drawBullets() {
    const ctx = this.ctx
    for (const b of this.bullets) {
      ctx.fillStyle = b.color || '#ffe66d'
      ctx.beginPath()
      ctx.arc(b.x, b.y, b.r, 0, Math.PI * 2)
      ctx.fill()
    }
  }

  // 护盾环：与 render.ts:307-315 同源（完整闭环，纯免疫窗无缺口）
  private drawShieldRing() {
    const v = this.v
    if (!v.shieldOn) return
    const ctx = this.ctx
    ctx.strokeStyle = '#dfe4ff'
    ctx.lineWidth = 3
    ctx.beginPath()
    ctx.arc(v.x, v.y, v.r + 8, 0, Math.PI * 2)
    ctx.stroke()
  }

  // 孢子云：与 render.ts:413-427 逐行同源 —— 22% 绿雾 + 50% 深绿描边，
  // 末 600ms 随 `(until − now)` 线性淡出（所以过期前它一定是"渐渐化掉"的）。
  private drawClouds(t: number) {
    const ctx = this.ctx
    for (const c of this.clouds) {
      const fade = Math.min(1, (c.until - t) / 600)
      ctx.globalAlpha = 0.22 * fade
      ctx.fillStyle = '#7cb342'
      ctx.beginPath()
      ctx.arc(c.x, c.y, c.r, 0, Math.PI * 2)
      ctx.fill()
      ctx.globalAlpha = 0.5 * fade
      ctx.strokeStyle = '#558b2f'
      ctx.lineWidth = 2
      ctx.beginPath()
      ctx.arc(c.x, c.y, c.r, 0, Math.PI * 2)
      ctx.stroke()
    }
    ctx.globalAlpha = 1
  }

  // 血量弧：与 render.ts:280-286 同源，绕体一圈显示剩余血量
  private drawHpArcFor(v: Virus) {
    if (v.priming || v.hp >= v.maxHp) return
    const ctx = this.ctx
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.75)'
    ctx.lineWidth = 2.5
    ctx.beginPath()
    ctx.arc(v.x, v.y, v.r + 3, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * (v.hp / v.maxHp))
    ctx.stroke()
  }

  private demoWorld(now: number) {
    return {
      now,
      nearestShip: () => ({ x: this.ship.x, y: this.ship.y }),
      // fan 的 telegraph 分支仅在 phase==='telegraph' 时画轨迹弧；演示给 'active' 不触发
      abilityStates: { get: () => ({ phase: 'active' }) },
    }
  }

  // 演示辅助特效（预警圈 / 锁定轨迹线 / 冲锋通道线 / 自爆预警，均非病毒本体）
  private drawExtras() {
    const ctx = this.ctx
    const v = this.v
    const H = this.H
    const sk = this.skill
    if (v.dead) return
    const cm = this.cycleMs
    // 注意：mid 的冲击环、slow 的范围环都由技能时钟推入 fx.rings（与游戏内同源视觉），
    // 此处不再自绘，避免两圈重叠。
    if (this.type === 'ghost' && sk && cm < sk.cast) {
      // 传送预警圈：telegraph 是玩家读招的唯一依据（手册 §0 第 3 条）。
      // 圈随预警进度渐亮，圈心就是 0.7s 后它会出现的位置。
      const p = cm / sk.cast
      ctx.strokeStyle = `rgba(176,190,197,${0.2 + 0.6 * p})`
      ctx.lineWidth = 2.5
      ctx.beginPath()
      ctx.arc(this.ghostTargetX, this.ghostTargetY, v.r + 6, 0, Math.PI * 2)
      ctx.stroke()
    } else if (this.type === 'fan' && sk && cm < sk.cast) {
      // 锁定轨迹线：从本体指向"预警时你在哪"，凸显它是瞄着你扫的
      ctx.strokeStyle = 'rgba(236,239,241,0.3)'
      ctx.lineWidth = 2
      ctx.setLineDash([8, 6])
      ctx.beginPath()
      ctx.moveTo(v.x, v.y)
      ctx.lineTo(v.x + Math.cos(this.fanLock) * 260, v.y + Math.sin(this.fanLock) * 260)
      ctx.stroke()
      ctx.setLineDash([])
    } else if (this.type === 'charger' && sk && cm < sk.cast) {
      ctx.strokeStyle = 'rgba(255,255,255,0.22)'
      ctx.lineWidth = 2
      ctx.setLineDash([8, 6])
      ctx.beginPath()
      ctx.moveTo(v.x - v.r, v.y)
      ctx.lineTo(v.x - v.r, H)
      ctx.stroke()
      ctx.setLineDash([])
    } else if (this.type === 'spore' && sk && cm < sk.cast) {
      // 通用预警圈：半径从 v.r 扩到 max(v.r + 18, range)，颜色取类型色
      // ——逐字照抄 world.ts:1058（spore 的 range 谱值是 0，所以外径就是 v.r + 18 = 60）。
      // 这是玩家读招的唯一依据（手册 §0 第 3 条）：圈一出，0.6s 后原地就会长出孢子云。
      const p = cm / sk.cast
      ctx.globalAlpha = 0.85 * (1 - 0.35 * p)
      ctx.strokeStyle = VIRUS_DEFS.spore.color
      ctx.lineWidth = 3
      ctx.beginPath()
      ctx.arc(v.x, v.y, v.r + 18 * p, 0, Math.PI * 2)
      ctx.stroke()
      ctx.globalAlpha = 1
    } else if (this.type === 'explode' && v.priming) {
      // 自爆预警圈（与游戏内蓄力预警同源观感）
      const p = 1 - v.primeTimer / 0.8
      ctx.strokeStyle = `rgba(255,146,72,${0.85 * p})`
      ctx.lineWidth = 3
      ctx.beginPath()
      ctx.arc(v.x, v.y, explodeRange(v.r, v.rank) * p, 0, Math.PI * 2)
      ctx.stroke()
    }
  }
}
