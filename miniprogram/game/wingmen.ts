// 副武器库：18 种，数据驱动 + 多指标缩放
//
// 设计原则：
// - v13 起全库一条共享双线：dmg（伤害线）/ rate（强度线，冷却/持续/
//   数量/宽度/充能/传导等机制参数），升级一次 = 全部 18 把同时 +1；
//   等级经 save.wingPower/wingRate 读写，统一走 config.wingTracksOf 入口
//   （id 参数仅为兼容保留）；v12 每把独立线（wingTracks）迁移为 max 合并
//   （save.ts toSharedWing），v12 独立双线设计于 v13 废除。
// - 数值基准（提交 B/C → 2026-09-15 策略 B）：13 把映射武器的伤害键 base = APK
//   原版对应 fu 的 L1 面板数值（dbButtle damage 列，见 apkData.ts APK_WING_SAMPLES[f][0]），
//   但每把整体乘面板缩放系数（WING_PANEL_K，由 tools/weaponDiag.ts 拟合生成）——旧
//   「面板=APK」绝对锚（曾把 w1 L1 edps 顶到主炮的 1322%、w7 到 8500 万倍）于
//   2026-09-15 放开，K 表与复核数值见 reports/WEAPON_AUDIT_20260915.md 表 D。
// 5 把原创无 APK 面板：按孪生设计档求 K（w11 塔参照 w3 激光；w18 核弹参照 w17 刃）。
// 【策略 B 后仅面板溯源信息】——成长曲线统一为主炮相对曲线，与映射关系无关。
// - 唯一例外 w12（泡泡机，2026-09-07 用户实测「一炮全灭」）：APK fu13 L1 面板
//   24800000 是原版「整关级」数值，直接挂进引擎关卡血量体系时 L120 单发 5.11e8
//   ≈ 整关预算（1.92e7）的 26.6 倍。重锚为 58000（策略 B 起并入 K：58000×K → 面板 30），
//   校验链：weaponMapCheck 断言 w12 例外 + tests.ts 回归；报告 BUBBLE_EXPLOSION_20260907。
// - 解锁越晚常态强度越高：档位目标（WING_TIER_TARGET 180%~250%）+ 主炮相对曲线
//   保证任意等级下「后解锁略强、不形成代差」。
// - 强度驱动各武器独有的冷却、持续、数量、宽度、充能或传导成长。
// - edps(p) 只做参数预检，不能代替真实引擎报告。
import { BOOSTLINE_BURN_SHARE, GROWTH_HARD_CAP, mainDpsAt, rateStats, THREAT_RANK, wingTracksOf } from './config'
import { SaveData, VirusType } from './types'
import { WING_CURVE, WING_CURVE_LVS } from './balanceCurve'

export type WingArchetype =
  | 'bounce'    // 留存反弹弹（能量炮：炮弹不消失，满员停射、空槽恢复）
  | 'pulse'     // 周期扇形脉冲（火焰/酸液）
  | 'beam'      // 预警全屏贯穿多段（激光炮）
  | 'missile'   // 惯性追踪爆发（跟踪导弹/蜂群导弹）
  | 'drone'     // 放出-回充僚机（浮游炮/先锋僚机狙）
  | 'boostline' // 双联增幅线
  | 'saw'       // 放出-回充近战（电锯切割器）
  | 'field'     // 部署力场（时间缓滞场）
  | 'bubble'    // 粘连位移+延迟爆炸（泡泡机）
  | 'blackhole' // 双体相遇成型（黑洞发生器）
  | 'reactive'  // 受击触发（圣光庇护）
  | 'chain'     // 体型单调传导（连锁闪电）
  | 'blade'     // 移动/蓄力/释放三态（激光利刃）
  | 'nuke'      // 全屏打击+沉默封技能（核弹发射器；击杀不抑制亡语——2026-09-10 用户定稿）
  | 'tower'     // 锁定最高血目标持续灼烧（地狱塔：伤害随时间线性+幂律增长，不转火）

export type Params = Record<string, number>

export type WeaponRole = 'single' | 'swarm' | 'line' | 'burst' | 'stable' | 'control' | 'setup' | 'assassin' | 'defense'

export interface WeaponTactics {
  preferredRange: number
  preferredY: number
  retreatClearance: number
  alignmentWeight: number
  aimMode: 'intercept' | 'area'
  projectileSpeed?: number
}

export interface WeaponCombatProfile {
  role: WeaponRole
  strengths: string
  weakness: string
}

export interface WeaponAIProfile extends WeaponTactics {
  targetWeights: Partial<Record<string, number>>
  clusterPreference: number
  cooldownDiscipline: number
  retreatThreshold: number
  stationMode: 'chase' | 'hold' | 'line' | 'edge' | 'orbit'
  lineFollowTarget?: boolean
}

export interface WeaponMilestone {
  level: 2 | 5 | 11 | 22 | 32 | 36
  label: string
  mult?: Params
  add?: Params
}

export interface WingmanDef {
  id: string
  name: string
  desc: string
  archetype: WingArchetype
  sub: string            // 原型内子类型
  unlockLevel: number
  color: string
  role: WeaponRole
  strengths: string
  weakness: string
  tactics: WeaponTactics
  milestones?: WeaponMilestone[]
  base: Params           // 1 级参数
  perPower: Params       // 火力每级乘区（缺省 1）
  perRate: Params        // 强度每级乘区（缺省 1；冷却类 <1）
  floor?: Params         // 参数下限
  ceil?: Params          // 参数上限
  // 2026-09-23 轮 7 新增（仅 w15 启用）：ceil 是否在里程碑之后**再钳一次**（权威上限）。
  // 缺省 false = 09-16 定稿的旧语义「cap 在里程碑前生效、里程碑可穿透 cap」——全库
  // 12 把携带手感的武器（w5/w6/w7/w8/w9/w10/w12/w14/w15/w16/w17/w18）依赖该语义作为
  // 真实强度（如 w7 增线 17.2s vs ceil 11），一次性后置会把它们全部当成 nerf。
  // w15 是唯一需要「上限即上限」的：无敌时长被里程碑放大到 6.55s（> 充能 3.6s）→ 永久无敌。
  capAfterMilestone?: boolean
  // 2026-09-24 标定轮2 新增：**动态交付效率系数**——只作用于真实战斗/经济口径
  // （resolveWingman 第 4 参 curIndexLv 传入时乘入 DMG_KEYS），静态档锚/曲线形状/面板
  // 三组硬闸门固定为「realMul=1 基线」零影响。语义：公式层（原版 APK 曲线形状）与
  // 实战交付的偏差一键标定——以前每把靠翻机制键（width/decay/radius/burn share…）
  // 手工修，现在统一为一个透明旋钮，真机复测后改一个数即可。
  // 标定来源 = 2026-09-24 三场 L63/L64 六机伤害统计，realMul = 档位目标 ÷ 实测偏差。
  // 缺省 1。
  realMul?: number
  edps: (p: Params) => number
}

// 伤害类参数：统一走「主炮相对曲线 + L1 面板缩放系数」（策略 B，2026-09-15 用户定稿）。
// 根因（reports/WEAPON_AUDIT_20260915.md）：APK 副武 fu 曲线与主炮主表曲线斜率不同，
// 旧「面板=APK、曲线=APK 副武表」在共享等级下后期必然爆涨/爆缩（L1：w1 至主炮 1322%、
// w7 至 85 万倍；L360：w1 786%、w7 0.7%）；α 幂修也收敛不了斜率差（残差 35.9%~95.5%）。
// 最终 B：成长曲线统一 = 主炮相对曲线（mainRelCurve）+ 每把面板系数（WING_PANEL_K）：
//   E~(L) = E(1) x K x mainRelCurve(L)，故 E~(L)/mainDPS(L) 恒等于档位目标
//   （WING_TIER_TARGET：180/190/200/210/215/220/250%），零残差、零参数维护。
// 曲线实现为逐级解析式（curveAt = 曲线目标÷legacyRel），perPower/perRate/里程碑的
// 涨势在比值里自动消去，于是经 DMG_KEYS 乘回后形状只由主曲线决定。
const DMG_KEYS = ['dmg', 'dotDps', 'lineDps', 'dps', 'coreDmg']

// 2026-09-24 标定轮2 v2 修正（用户定稿）：**强度线不承载伤害**。曾试验 strGain
// （每级 +8% 伤害）被否决——强度语义 = 机制关键参数（间隔/半径/持续/蓄力/弹数等，
// 见各 def perRate，斜率已整体加陡 ~×2），伤害成长专属伤害线（wingPower），
// 两轨职能不重叠。强度收益小的原始问题由「perRate 斜率加倍」解决，不走伤害乘区。

// ---- 策略 B 数值（2026-09-16 重排定稿）：档位目标 + L1 面板系数 + 主炮相对曲线 ----
// WING_TIER_TARGET：副武输出 ÷ 主炮同等级 DPS 的目标百分比（用户定稿，保留阶梯）。
// 2026-09-16 全库重排（reports/WEAPON_REPROFILE_20260916.md）：解锁档实测逐把收敛后定——
// w1 190（间隔 2.2s 留存制）、w2-4 200、w5-8 215、w9 220、w10 200（用户定稿不动）、
// w11-13 220、w14-15 230、w16 235、w17 240、w18 250（全屏特例）。后解锁略强，不形成代差。
// 2026-09-23 轮 6（人工真机测试反馈「能量炮很强，但有些副武数值严重不够」）：
// 两张独立实测（tools/weaponScenarioDiag 多场景矩阵 + tools/weaponDeepDiag 有效 DPS 画像）
// 交叉判定「实测强度顺序」与「档位阶梯」不一致——w1 实测 +6~+46%（远超其 190% 档）、
// w4/w9/w10/w14/w18 亦常年超档，而下列 6 把在**专属画像场景三段实测全负或随级恶化**：
//   w5 浮游炮  +8.1/+4.1/+6.9（画像）但多场景 -14.6~+2.4（全 ≤0）
//   w8 电锯    -5.2/-12.6/-4.4（三段全负）
//   w13 蜂群   -6.1/-3.9/-14.1（三段全负）
//   w15 圣光   +11.1/+5.5/-31.0，多场景 -36.8~-3.7（全负）
//   w16 闪电   +12.8/+9.2/-18.6（高段翻负）
//   w17 利刃   -1.7/-12.4/-42.2（随级严重恶化）
// 处理：只对上述 6 把做**定向**档位上调（+16%~+22%，K 按新档/旧档线性重锚保持三组静态断言
// 零残差），其余 12 把档位一律不动——不是整体抬（用户明确「不是副武整体不行」）。
// w11 地狱塔 -47.8% 出现在「24 只薄血快怪」场景，是「锁定单体 + 单点无限叠加」的结构性
// 弱群（其 Boss 画像 +42.9~+44.8），加数值不解决——该登记于 2026-09-28 轮 10 被用户
// 新定稿部分取代（单体系整体上调 + 熔蚀机制，见下）。
export const WING_TIER_TARGET: Record<string, number> = {
  w1: 190, w2: 220, w3: 240, w4: 250,
  w5: 275, w6: 265, w7: 215, w8: 255,
  w9: 220, w10: 200, w11: 255, w12: 220, w13: 290,
  w14: 250, w15: 280, w16: 300, w17: 300,
  w18: 250,
}
// 2026-09-28 轮 11（同日三连反馈修正，reports/SUBWEAPON_BUFF_R10_20260928.md §6）：
// - w17 340→300（**砍 −11.8%**，用户「激光利刃强的过分了，数值需要砍」——轮 10 的 +9.7%
//   撤销再下探，与 w16 300 齐平；K 反向重锚 ×300/340）；
// - w13 265→290（+9.4%，用户「蜂群导弹也需要加强，现在的数值也太弱」）；
// - w5 250→275（+10%，用户「w5 为啥没加强」——浮游炮全屏索敌逐个点杀，纯单体组定稿
//   = w5/w6/w11 三把；w5 275 与 w6 265 的轻微倒挂为单体定稿优先，登记不追平）。
// 轮 10 的 w3/w4 上调维持：两者是「单体主场/半 AoE」（贯穿纵列、锁定+溅射）而非纯单体，
// 档位属群伤带校准；w11 255 / w6 265 轮 10 已抬不动。
// 熔蚀限伤口径（用户「地狱塔的机制还是要走 BOSS 限伤的」）：updateTower 熔蚀走
// damageVirus 统一入口，Boss 单次限伤 5%/跳（满强度 2.21% < 5% 不触单次钳）+
// 12%/s 秒级令牌桶为总闸——熔蚀与灼烧共享桶，Boss 战时长地板由桶守死，无任何绕过。
// 2026-09-28 轮 10（用户定稿「适当增强地狱塔；纯单体伤害的都适当增强，单体太吃亏；
// 地狱塔叠加速度快一点 + 加一个跟强度有关的叠加百分比伤害设定」）：
// - 单体系档位上调 5 把（K 线性重锚，任意等级等倍）：w3 220→240（贯穿单体主场）、
//   w4 225→250（锁定单体的 Boss 杀手，同步抬保持 w3<w4 阶梯）、w6 240→265（+10.4%，
//   顺带修复 w5 250 > w6 240 的旧倒挂）、w11 230→255（+10.9%）、w17 310→340（+9.7%）。
//   w16 单体已由轮 9 雷球灼烧修复达标（-1.5%）不重复抬；w10 200 时间场 / w18 250 全屏
//   红线条维持。
// - w11 叠加提速：ramp 0.12→0.15（线性项 +25%），grow 0.012 不动——蓄到 2× 需时
//   6.63s→5.68s（刚解锁档）。
// - w11 新机制「熔蚀」：每 2s 对当前灼烧目标按其最大生命 searPct 结算一次直伤
//   （走 damageVirus 全口径：单次限伤/秒级令牌桶/护盾/相位照常），searPct base 0.4%、
//   perRate.searPct 1.05 随强度线幂成长（L36 ×5.516 → 2.21%/跳）。**跟强度线挂钩是
//   用户本次点名**——与「强度线不承载伤害」定稿的关系：熔蚀是机制键族（同 w15 无敌
//   perRate.invincible / 击退 perRate.knockback 的先例），不是通用伤害乘区。前期灼烧
//   蓄力低时熔蚀承担主要增量（修「启动慢」体感），后期灼烧主导时被 Boss 秒级桶自然
//   压顶——Boss 战时长地板不变。edps 静态公式不含熔蚀（档内机制增强，同轮 8 传导
//   衰减 / 轮 9 雷球灼烧口径）。
// 其余 12 把不动。
// 2026-09-23 轮 8（用户与朋友联机实测反馈「黑洞没那么毁天灭地 / 闪电是废物 /
// 那几个单体好像还得加强」）——三把定向档位上调（K 线性重锚，任意等级等倍）：
//   w14 230→250（+8.7%）：黑洞本体数值上调，配合成型机制三连改（核心提速/提前武装/
//     成型点锚定敌群/牵引与半径上调，见 w14 定义段），把「机制怪」的毁天灭地感补回来；
//   w16 275→300（+9.1%）：闪电本质单体（主目标吃满、传导链对 Boss 零贡献——矩阵
//     口径「链条转到已死目标过量损耗」），单体档从 275 提到 300；传导衰减 0.5→0.7
//     另在真实口径 +43% 群体总量（登记为档内机制增强，见 fireChain）；
//   w17 290→310（+6.9%）：单体系（妖梦居合）继续按轮 6 的「随级恶化」结论补档。
// 其余 15 把不动（w10 200 时间场 / w18 250 全屏特例红线条维持）。
// 2026-09-23 轮 7（用户二次人工反馈「我感觉 w2 3 4 6 也需要加强」）——档位再上调 4 把：
//   w2 200→220（+10.0%）、w3 200→220（+10.0%）、w4 200→225（+12.5%）、w6 215→240（+11.6%）
//   （w11 220→230 属同轮「提高叠加速度」，见其定义段）。四把原档同为「中前期 200/215」，
//   轮 6 把 w5/w8 抬到 250/255 后，w2-w4 与 w5 之间出现 200→250 的断崖、w5(250) > w6(215)
//   的倒挂——本轮补齐缺口，同时把 w6 拉回 w5 之上（250→240 仍留 250 的 w5 为同族更强档）。
// 其余 12 把（含 w10 200 时间场 / w18 250 全屏特例两条红线条）不动。
// 档位调整（轮 6，旧 → 新）：w5 215→250、w8 215→255、w13 220→265、w15 230→280、
// w16 235→275、w17 240→290；其余不变（w10 200 时间场 / w18 250 全屏特例红线条维持）。
// WING_PANEL_K：L1 面板缩放系数，由 tools/weaponDiag.ts 依 K=(target/100)/(E(1)/mainDPS(1))
// 反解（表 D，reports/WEAPON_AUDIT_20260915.md）。13 把映射 = APK fu L1 面板 × K；w12 为
// 2026-09-07 重锚 58000（BUBBLE_EXPLOSION_20260907）；5 把原创按孪生参数同式求值。
// 2026-09-16：主炮 ×2（config.MAIN_DMG_MUL）后全部 ×2 保持相对档位——档锚点/曲线
// 形状/L1 面板三组静态断言全是比值或恒等式，两路 ×2 对消零净变，只有战斗内主炮真实伤害翻倍。
// 同日 w1 跟随：发射间隔 1.6→2.2（用户定稿只调节奏，同屏上限 100 不削）——间隔只
// 影响 eDPS 直射项 (dmg×count)/interval，留存项 (dmg×maxAlive×0.035) 与间隔无关，
// 故 K 仅按两占比加权放大 1.0431（×1.375 全量放大是错的，实测档锚 237% 已修正回 180%）。
// 2026-09-16 主炮 ×2 已并入本轮档（K×2 对消两路）；同日重排时按新档逐一重锚：
// K_new = 旧值 × 新档/旧档（档位是 E(1)/mainDPS(1) 的目标百分比，线性缩放保持 0 残差）——
// w1 190×、w2-4 200×、w5-8 215×、w9 220×、w10 200=、w11-13 220×、w14-15 230×、
// w16 235×、w17 240×、w18 250=。w1 另含 2.2s 间隔的直射/留存加权（见上）。
// 2026-09-16 轮 3（w2/w9 超档收敛）：pulse 公式 H 对齐实机——以 share 空间
// 均值归零为基准三轮定稿（首轮 H=6.48/7.04 按 r 算术均值求，被 splitTree 高瀑行
// 拉偏，实测 dev 均值仍 -6.9%/-5.2%；改按「15 档 share 均值 = 目标 share」数值求解
// 得到 w2 H=5.2832、w9 H=5.6285）。K 与 H 解耦：真实战斗伤害只被 K 缩放、H 只
// 出现在静态 eDPS 公式 → 每轮迭代 = K 按实测 dev 反除（真实归零）+ H 按锚点反解
// （静态保持 220）。w2 无 dot 项，K 精确 0.95959596×1.8/5.2832=0.32693685（比值
// 恒等，静态三断言零残差）；w9 含 dotDps 项（dot 项不随 H 放大），H 上调 K 下调
// 各轮迭代：4.9628→5.2694→5.6285 同步 K 0.11379558→0.10762845→0.10353731→
// 0.10148727（最后一轮按 b=0.526、C=352.20 反解出精确锚点 220.00），实测 dev
// +30%→+3.9%→+2.0%→+1.7%（reports/WEAPON_DEEP_20260916.md w9 段）。
// 2026-09-16 轮 3b（w11/w14 静态值越档收敛，同日定稿）：w11/w14 静态公式显著
// 低估真实行为——旧 t=4 采点远低于实战连续灼烧（deepDiag 实测塔单目标常烧 9-11s）、
// w14 理论多目标系数 2.2/3 低于真实命中数（敌群被吸后持续吃圈伤）。收敛法与轮 3
// 同构：edps 公式对齐实机（w11 采点 t=4→10.15；w14 系数 2.2/3→10.6460/14.5174），
// K 反缩保持档锚逐点恒等（K×edps 同步缩放，静态三断言零残差）——w11 K
// 0.0104068118→0.00785704、w14 K 0.00132175850→0.00027314；真实输出按
// r=r0 归零，实测 dev 带收窄（w11 −17.0~+44.7、w14 −42.6~+33.5，见报告 w11/w14 段）。
// 2026-09-16 轮 4 收敛（w13/w17/w15 落档，同日定稿）：三把落档场景均值反推——
// w13 蜂群：静态 1.6 命中假设在 cluster 场景偏乐观（Boss 小群 dev −7~−17 常驻），
// K 0.0100429221→0.0105059479 上修（真实 +4.6%，cluster 拉回中带、fastMobs 仍 +7 合理）；
// w17 蓄力斩：静态 dmg/4 假设高于 AI 实机蓄力节奏（AI 移动打断蓄力 → 群斩 +27~30% 超线），
// K 0.00031541880→0.00027911933 下修（真实 −9.2%，群斩超线压制、单 Boss −43% 结构性
// 登记——巨体不撞蓄力且 AI 不站桩，报告 w17 段）；公式 dmg 项系数按锚点方程反解：
// 混合项（dps + dmg×H）下 H×K 恒等不精确成立，H=(240%·mainDps(1)/K − dps)/dmg
// 逐值求解 → 0.3145995（四条锚点 240.00% 零残差）。
// w15 圣光：触发反伤节奏与静态 (dmg/recharge)×1.2 接近（dev +1.6% 带内），
// K 0.000147435897→0.000144107025 微修归零；机制/压力 L270 −28~−30 结构性登记
// （受撞触发密度摊薄，报告 w15 段）。
// 2026-09-17 轮 5 收敛（w5/w6/w7/w8/w12 落档定稿）：五把按解锁档/+60/+120
// 深度实测 share 域三轮迭代（K × 1/(1+dev) 收敛慢，改按「share = wing/
// (main+wing) 恒等反解」λ = (tier/100)/x、x = s/(1−s) 精确归零）——最终 share
// 均值 vs 目标：w5 68.42/68.25、w6 68.24/68.25、w7 67.79/68.25、w8 68.21/
// 68.25、w12 68.60/68.75（≤0.46pt）；锚点 K×H 守恒恒等于 215/220 零残差。
// K 轨迹：w5 0.0123077→0.0114182→0.0108242→0.00954690；w6 0.0084753→
// 0.0081313→0.0078864→0.00735994；w7 0.00050519→0.00054450→0.00057697→
// 0.00068831；w8 0.0035304→0.0037386→0.0038832→0.00419393；w12 0.00113793→
// 0.0010267→0.00095218→0.00091410。H 同步反向：w5 ×1.289181613、w6
// ×1.151540435、w7 ×0.183488198（0.25 系数）、w8 →1.346852220、w12 →1.24486658。
// dev 带为场景结构散布登记不修：w5 −5.8~+8.2、w6 −10.8~+10.1、w7 −14.9~
// +13.3、w8 −15.4~+16.4、w12 −31.9~+17.4（w12 单Boss 掉档 = 泡泡捕集低效，
// 报告轮 5 段）。check:balance 四点全绿。
export const WING_PANEL_K: Record<string, number> = {
  // 2026-09-17 单体组定稿：K×e1 守恒重锚（base/节奏变化 → 曲线形状与档锚零残差不动）——
  // w4 e1 3133.3333→3854.5455 → K 0.0127659576→0.0103773586（弹头提速 interval 2.4→2.2）；
  // w5 e1 4504.0783→5461.1166 → K 0.009546896665→0.0078738421（dmg 559→610 + interval 0.4→0.36，
  //   射速节奏真实生效）；
  // w6 e1 5842.4328→7372.2959 → K 0.007359943500→0.0058326438（dmg 934→1100 + interval 0.45→0.42）；
  // w13 保持基线不动（用户「等幅」红线，画像 dev 回 -1.0pt 带内）；K 0.0105059479；
  // w17 e1 171971.9168→198587.0345 → K 0.00027911933→0.0002417111（dmg 306400→340000、
  //   chargeRate 1→1.15 + maxCharge 2.5→4 满蓄更高，AI 蓄力节奏真实受益）。
  // 锚点/曲线/面板三组断言在 check:balance 全绿验证。
  // 2026-09-17 群体组定稿：w2 interval 0.95→0.85（喷射频率，K×e1 守恒重锚）、
  // w3 width 16→20（微加宽，非公式键零动）、w8 duration 3.5→4.4 + cooldown 8→6.5
  // （占空 44%→68%，用户点名 CD 长，K×e1 守恒重锚）、w12 aoe 130→170 + maxCatch 4→5
  //  （公式 min(3,·) 截断 → K 不动，纯真实覆盖增益）、w14 pull 55→72（成型提速，
  //   公式外自由键）、w16 dmg 6300→8800 + jumps 3→4 + range 200→230（K×e1 守恒
  //   重锚，range 为自由键真实传导）。
  // 2026-09-23 轮 6 定向重锚（K_new = K_old × 新档/旧档，线性缩放 → 档锚/曲线/面板零残差）：
  // w5 ×1.1627906976744187、w8 ×1.1860465116279070、w13 ×1.2045454545454546、
  // w15 ×1.2173913043478262、w16 ×1.1702127659574468、w17 ×1.2083333333333333
  // 2026-09-23 轮 7（w2/w3/w4/w6 档位上调 + w11 提速同步重锚）：
  //   w2 200→220 ×1.1、w3 200→220 ×1.1、w4 200→225 ×1.125、w6 215→240 ×1.1162790697674418；
  //   w11 220→230 且 ramp 0.09→0.12 / grow 0.014→0.012——edps = dps×(1+ramp·10.15+grow·10.15^1.5)
  //   的括号由 2.366217 升到 2.606043，故 K 需再乘括号比（2.366217/2.606043）=×0.9492446，
  //   合 K ×(230/220)×0.9492446 = 0.00357597→0.0033944702（静态四锚点仍逐点 230.00%）。
  // 2026-09-23 轮 8（w14/w16/w17 档位上调线性重锚，K_new = K_old × 新档/旧档 × 公式内其他变更反比）：
  //   w14 230→250：K 0.00027314 → ×(250/230) = 0.0002968913（pull/radius 为公式外自由键，零联动）；
  //   w16 275→300 且 interval 1.9→1.6（floor 0.8→0.672 保持同一夹取点 → 全档等比）：
  //     edps ∝ dmg/interval → K 再 ÷(1.9/1.6)，合 K ×(300/275)×(1.6/1.9) = 0.00395833338298 → 0.0036363636；
  //   w17 290→310：K 0.0002920675791670 → ×(310/290) = 0.0003122078。
  //   三把静态四锚点分别逐点 250.00% / 300.00% / 310.00%，曲线形状/面板断言零残差。
  // 2026-09-28 轮 10（单体系 5 把档位上调线性重锚，K_new = K_old × 新档/旧档 × 公式内变更反比）：
  //   w3 220→240：K 0.0400255878 → ×(240/220) = 0.0436642776；
  //   w4 225→250：K 0.011674528425 → ×(250/225) = 0.01297169825；
  //   w6 240→265：K 0.006510858195348836 → ×(265/240) = 0.00718907259069767；
  //   w17 310→340：K 0.0003122078 → ×(340/310) = 0.000342421458064516；
  //   w11 230→255 且 ramp 0.12→0.15（grow 0.012 不动）——edps 括号(10.15) 由 2.6060434074
  //     升到 2.9105434074，K 需再乘括号比（2.6060434074/2.9105434074 = 0.8953803612），
  //     合 K ×(255/230)×0.8953803612 = 0.003394470224604268 → 0.00336970523401422
  //     （edps 比自检：K_new×新括号 / K_old×旧括号 = 255/230 精确成立，静态四锚点仍逐点 255.00%）。
  //   熔蚀 searPct 为公式外新键（比例键，不入 DMG_KEYS/edps），零联动。
  // 2026-09-28 轮 11（w17 砍 / w13、w5 抬，三把线性重锚 K_new = K_old × 新档/旧档）：
  //   w17 340→300：K 0.000342421458064516 → ×(300/340) = 0.000302136580645161；
  //   w13 265→290：K 0.0126548917886 → ×(290/265) = 0.0138487495045057；
  //   w5 250→275：K 0.00915563034884 → ×(275/250) = 0.0100711933837240。
  //   三把静态四锚点分别逐点 300.00% / 290.00% / 275.00%，曲线形状/面板断言零残差。
  w1: 0.29842280,   w2: 0.321774684,  w3: 0.0436642776, w4: 0.01297169825,
  w5: 0.0100711933837240, w6: 0.00718907259069767, w7: 0.000688312608, w8: 0.00321485699302,
  w9: 0.09978071,   w10: 0.00128250740, w11: 0.00336970523401422, w12: 0.000914098845,
  w13: 0.0138487495045057, w14: 0.0002968913, w15: 0.0001754346391300,
  w16: 0.0036363636, w17: 0.000302136580645161, w18: 0.00022910642,
}
// 主炮相对曲线（成长形状事实源）：mainRelCurve(L) = mainDpsAt(L,L)/mainDpsAt(1,1)。
// 全库 18 把共用此函数，E(L) 只由主炮与 K 决定（key numeric）。
export function mainRelCurve(lv: number): number {
  const L = Math.max(1, Math.round(Number.isFinite(lv) ? lv : 1))
  return mainDpsAt(L, L) / mainDpsAt(1, 1)
}

// ---- 翼轨产出加成（2026-09-23 轮 6 用户定稿「修复翼伤害轨升级无效」）----
// 背景：09-21 的「曲线索引 = max(翼轨, 主炮战斗行)」保底修好了「副武落后主炮 150 级 →
// 只剩 0.1% 刮痧」，但副作用是——**翼伤害轨（save.wingPower）在主炮行以下时完全空转**：
// 玩家花钱升翼伤轨，实际伤害一点不涨（curveRaw 被主炮行顶住）。用户要求修。
// 形态：gain = 1 + WING_TRACK_OUTPUT_GAIN × clamp((翼轨−1)/(主炮行−1), 0, 1)
//   · 翼轨零投入        → gain = 1.0（档位表基线，静态等档口径不变）
//   · 翼轨与主炮行同步  → gain = 1.3（吃满；超出主炮行也封顶在此，更高部分由曲线索引
//     max(翼轨,主炮行) 继续给量，避免与指数曲线叠乘爆表）
//   · 每升一级翼伤轨都真实涨伤害（前期主炮行小 → 单级回报最大，后期递减）
// 生效范围：**仅真实战斗口径**（resolveWingman 第 4 参 curIndexLv 传入时，即世界内解析与
// 经济/模拟同构口径）。静态档锚/曲线形状/面板三组硬闸门固定为「翼轨零投入基线」，
// 与 09-21 的保底（同为第 4 参专有）保持同一分层：静态管预算，动态管投资回报。
// 数值：实机经济档（L300：主炮行 280 / 翼轨 127）gain ≈ 1.136（+13.6%），与轮 6 的 6 把
// 定向上调叠加后弱档副武整体 +32%~+38%，强势档（w1 等）只吃 +13.6%，档间差收窄。
export const WING_TRACK_OUTPUT_GAIN = 0.3

export function wingTrackOutputGain(wingPower: number, mainRow: number): number {
  const w = Math.max(1, Math.round(Number.isFinite(wingPower) ? wingPower : 1))
  const m = Math.max(1, Math.round(Number.isFinite(mainRow) ? mainRow : 1))
  if (m <= 1) return w > 1 ? 1 + WING_TRACK_OUTPUT_GAIN : 1
  const closed = Math.max(0, Math.min(1, (w - 1) / (m - 1)))
  return 1 + WING_TRACK_OUTPUT_GAIN * closed
}
// 2026-09-08（v14）：副武库扩为 18 把——地狱塔插入 w11，原泡泡 w12、蜂群 w13 … w18
export const WING_MAP: Record<string, string> = {
  w1: 'fu01', w2: 'fu02', w3: 'fu03', w4: 'fu04', w5: 'fu05', w6: 'fu06',
  w7: 'fu12', w8: 'fu08', w12: 'fu13', w14: 'fu09', w15: 'fu10', w16: 'fu07', w17: 'fu11',
}
// 5 把原创无 APK 面板：按孪生设计档求 K（w11 塔参照 w3 激光；w18 核弹参照 w17 刃）。
// 【策略 B 后仅面板溯源信息】——成长曲线统一为主炮相对曲线，与映射关系无关。
export const WING_ORIG_REF: Record<string, string> = { w9: 'w12', w10: 'w12', w11: 'w3', w13: 'w12', w18: 'w17' }

// APK 原版对数插值相对形状（策略 A 遗产；2026-09-15 起运行时曲线由 mainRelCurve
// 承担，本函数仅供 APK 对账/历史测试，不再参与 resolve 计算）。
export function apkRel(id: string, lv: number): number {
  const fu = WING_MAP[id] || (WING_ORIG_REF[id] ? WING_MAP[WING_ORIG_REF[id]] : null)
  if (!fu) return 1
  const lvs = WING_CURVE_LVS
  const vals = WING_CURVE[fu]
  if (!vals || vals.length === 0) return 1
  const base = vals[0] || 1
  const L = Math.max(1, Math.round(lv))
  if (L <= lvs[0]) return 1
  const last = lvs.length - 1
  if (L >= lvs[last]) return vals[last] / base
  for (let i = 1; i <= last; i++) {
    if (L <= lvs[i]) {
      const t = (L - lvs[i - 1]) / (lvs[i] - lvs[i - 1] || 1)
      const la = Math.log(vals[i - 1] / base)
      return Math.exp(la + (Math.log(vals[i] / base) - la) * Math.max(0, Math.min(1, t)))
    }
  }
  return vals[last] / base
}

// 无曲线参数展开（与 resolveWingman 的硬段一致；curve=1）。仅用于 legacyEdps 计算。
function legacyParamsOf(def: WingmanDef, hardPower: number, hardRate: number): Params {
  const p: Params = {}
  for (const k of Object.keys(def.base)) {
    const pm = def.perPower[k] !== undefined ? def.perPower[k] : 1
    const rm = def.perRate[k] !== undefined ? def.perRate[k] : 1
    let v = def.base[k] * Math.pow(pm, hardPower - 1) * Math.pow(rm, hardRate - 1)
    if (def.floor && def.floor[k] !== undefined) v = Math.max(def.floor[k], v)
    if (def.ceil && def.ceil[k] !== undefined) v = Math.min(def.ceil[k], v)
    p[k] = v
  }
  for (const milestone of def.milestones || []) {
    if (hardRate < milestone.level) continue
    for (const [key, value] of Object.entries(milestone.mult || {})) p[key] = (p[key] || 0) * value
    for (const [key, value] of Object.entries(milestone.add || {})) p[key] = (p[key] || 0) + value
  }
  // 与 resolveWingman 同语义（轮 7）：capAfterMilestone 武器在此也做权威上限，保证
  // legacy 形状（curveAt 的分母）与真实解析参数逐值同构。
  if (def.capAfterMilestone) {
    for (const [k, c] of Object.entries(def.ceil || {})) {
      if (p[k] !== undefined) p[k] = Math.min(p[k], c)
    }
  }
  return p
}

// 解析式曲线（滑动缓存：同 (def, p, r) 幂等，战斗内每武器低频率多次取值）
const curveCache = new Map<string, number>()
// curveAt：hardPower/hardRate 驱动 legacy 相对形状（1~100 硬段，与 legacyParamsOf
// 口径一致）；rawPower 喂主炮相对曲线（策略 B，2026-09-15）——mainRelCurve 直查
// APK 主表 1..2700 全行（无钳制），101+ 增长由主炮表供给，副武与主炮全程同构
// （每把再乘 WING_PANEL_K，见上「策略 B 数值」）——旧实现（apkRel 34 点对数插值、
// 100+ 截档）导致的「副武后期 0.7% 刮痧」随之根除，见
// reports/BALANCE_WING_CURVE_20260911.md / WEAPON_AUDIT_20260915.md。
function curveAt(def: WingmanDef, hardPower: number, hardRate: number, rawPower: number): number {
  const key = `${def.id}@${hardPower}:${hardRate}:${rawPower}`
  const hit = curveCache.get(key)
  if (hit !== undefined) return hit
  const e1 = def.edps(legacyParamsOf(def, 1, 1))
  const eL = def.edps(legacyParamsOf(def, hardPower, hardRate))
  const K = WING_PANEL_K[def.id] !== undefined ? WING_PANEL_K[def.id] : 1
  const c = e1 > 0 && eL > 0 ? mainRelCurve(rawPower) * K / (eL / e1) : 1
  curveCache.set(key, c)
  return c
}

// 主武器射速阶梯的相对 DPS 倍率（1 级 = 1）：弹道数 × 射速的复合增长
const LADDER_BASE = (() => {
  const r = rateStats(1)
  return r.bullets / r.interval
})()

export function rateLadder(lv: number): number {
  const r = rateStats(Math.max(1, Math.round(lv)))
  return (r.bullets / r.interval) / LADDER_BASE
}

// 解析某武器（副武器）在指定等级下的实际参数
// curIndexLv（可选，2026-09-21）：主炮相对曲线的索引行——战斗侧传「max(wingPower,
// 主炮战斗行)」解决「升级预算全砸主炮、wingPower 落后主炮 150 级 → 副武曲线查表
// 指数掉队 → 后期副武只剩主炮 0.1%（档位目标 200~250%）」的经济档失联
// （reports/WING_INDEX_CLAMP_20260921.md）。缺省 = powerLv（一切静态等档
// 校验、工具、既有调用零变化：L=L 时 max(L,L)=L，档锚逐级等号原样成立）。
export function resolveWingman(def: WingmanDef, powerLv: number, rateLv: number, curIndexLv?: number): Params {
  const p: Params = {}
  // Phase 7（V4FLASH）：火力/强度的硬成长段为 1~100——perPower/perRate 乘区、
  // 里程碑全部按硬段等级结算（逐值不变，武器闸门口径不升级）；
  const hardPower = Math.max(1, Math.min(GROWTH_HARD_CAP, Math.round(powerLv)))
  const hardRate = Math.max(1, Math.min(GROWTH_HARD_CAP, Math.round(rateLv)))
  const curveRaw = curIndexLv !== undefined ? Math.max(powerLv, curIndexLv) : powerLv
  const curve = curveAt(def, hardPower, hardRate, Math.round(curveRaw))
  // 轮 6：翼轨产出加成，仅真实战斗口径（第 4 参传入）生效；静态等档调用恒 1（档位基线不动）
  const trackGain = curIndexLv !== undefined ? wingTrackOutputGain(powerLv, curIndexLv) : 1
  // 2026-09-24 标定轮2 v2：每把动态交付效率（realMul），仅动态口径生效（静态三闸门 = 1 基线）。
  const realMul = def.realMul ?? 1
  for (const k of Object.keys(def.base)) {
    const pm = def.perPower[k] !== undefined ? def.perPower[k] : 1
    const rm = def.perRate[k] !== undefined ? def.perRate[k] : 1
    let v = def.base[k] * Math.pow(pm, hardPower - 1) * Math.pow(rm, hardRate - 1)
    // 策略 B：曲线乘在伤害键上（DMG_KEYS），曲线 = mainRelCurve×K/legacyRel——输出
    // 形状只由主炮与面板系数决定，武器自身参数成长不再影响输出曲线（行为照常驱动）
    if (DMG_KEYS.indexOf(k) >= 0) v *= curve
    if (def.floor && def.floor[k] !== undefined) v = Math.max(def.floor[k], v)
    if (def.ceil && def.ceil[k] !== undefined) v = Math.min(def.ceil[k], v)
    p[k] = v
  }
  for (const milestone of def.milestones || []) {
    if (hardRate < milestone.level) continue
    for (const [key, value] of Object.entries(milestone.mult || {})) p[key] = (p[key] || 0) * value
    for (const [key, value] of Object.entries(milestone.add || {})) p[key] = (p[key] || 0) + value
  }
  // 轮 7（2026-09-23，仅 capAfterMilestone 武器）：把 ceil 重新变成**权威上限**。
  // w15 圣光庇护的无敌时长在旧语义下被三个里程碑（L5 ×1.4 / L22 ×1.2 / L36 ×1.3 = ×2.184）
  // 后置放大：ceil.invincible 写 3 实际给出 3×2.184 = 6.55s，而充能已被压到 3.6s → 事实上
  // 的永久无敌（用户反馈「w15 的无敌时间太长」）。后置钳一次即可把上限变成承诺值。
  if (def.capAfterMilestone) {
    for (const [k, c] of Object.entries(def.ceil || {})) {
      if (p[k] !== undefined) p[k] = Math.min(p[k], c)
    }
  }
  // 注（2026-09-16）：clamp 后置（cap 权威）曾实施后全表审计——携带手感的大半武器
  // （w5/w6/w7/w8/w9/w10/w12/w14/w15/w16/w17/w18 等）现状依赖「cap 里程碑後穿透值」
  // 作为真实强度（如 w15 无敌 6.5s vs ceil 3、w7 增线 17.2s vs 11），一次性后置 clamp
  // 会把全部这些当作 nerf。故退回「clamp 先行」原逻辑，cap 语义按「预载阶段（阶段 3 逐
  // 把」重新校准，每把动实时自动同步对应 cap；此条款仅 w1/w4/w18 等定点修复的 cap
  // 已直接对齐（分别 150/3/0.8）
// 2026-09-11：软增长段（0.18·log2 / 0.10·√g）整体撤销——那是 APK 副武曲线
  // 截在 L100 时的替代性续长约算；2026-09-15 策略 B 起曲线改为主炮相对曲线
  // （mainRelCurve 7200 行全量），101+ 的成长由主炮表供给。软段函数保留给报告
  // 与兼容导出（BALANCE_WING_CURVE_20260911.md / WEAPON_AUDIT_20260915.md）。
  // 轮 6：翼轨产出加成在**全部 floor/ceil/里程碑结算之后**统一乘到伤害键上——保证
  // 「升一级翼伤轨 = 伤害真涨」不被任何 cap 吃掉（cap 语义仍先作用于武器自身参数）。
  // 标定轮2：每把交付效率（realMul）同点乘入，**只走动态口径**（第 4 参传入），
  // 静态等档路径（档锚/曲线/面板三闸门）恒为基线零影响。
  if (curIndexLv !== undefined) {
    for (const k of DMG_KEYS) if (p[k] !== undefined) p[k] *= trackGain * realMul
  }
  return p
}

export function nextWingmanMilestone(def: WingmanDef, rateLv: number): WeaponMilestone | null {
  return (def.milestones || []).find(m => rateLv < m.level) || null
}

// 副武定位（`WingmanDef.role`）的中文标签——供 UI 展示用。
// 2026-09-23：此前主页/编队卡片直接渲染 `{{item.role}}`，把内部枚举原样显示给玩家
// （例如能量炮卡片上出现一行孤零零的 "stable"）。role 是分类键、不是文案，展示层一律走这里。
export const ROLE_LABEL: Record<string, string> = {
  stable: '稳定输出',
  swarm: '蜂群覆盖',
  line: '直线贯穿',
  burst: '爆发输出',
  assassin: '斩首',
  setup: '增幅铺垫',
  control: '控场',
  defense: '防御反制',
  single: '单体攻坚',
}

export function roleLabel(role: string | undefined): string {
  if (!role) return ''
  return ROLE_LABEL[role] || role
}

export function weaponTactics(def: WingmanDef): WeaponTactics {
  return def.tactics
}

export function weaponAIProfile(def: WingmanDef): WeaponAIProfile {
  const tactics = weaponTactics(def)
  const role = def.role
  const stationMode: WeaponAIProfile['stationMode'] = role === 'setup' || role === 'line' ? 'line'
    : role === 'swarm' ? 'edge'
    : role === 'control' ? (def.sub === 'bubble' ? 'edge' : 'hold') // 轮 8：黑洞/时间缓滞场=部署型站桩玩法（部署点跟随主机，乱动把黑洞/力场拖低），泡泡机保持 edge 侧翼
    : role === 'defense' ? 'orbit' : role === 'stable' ? 'hold' : 'chase'
  const targetWeights: Partial<Record<string, number>> = {
    healer: role === 'assassin' || role === 'burst' ? 2 : 1.2,
    summoner: role === 'assassin' || role === 'burst' ? 1.8 : 1.1,
    devourer: role === 'assassin' ? 2 : 1,
    shield: role === 'burst' || role === 'assassin' ? 1.6 : 0.8,
    isBossClone: role === 'swarm' || role === 'control' ? 1.5 : 1.1,
  }
  return {
    ...tactics,
    targetWeights,
    clusterPreference: role === 'swarm' || role === 'control' ? 1.5 : role === 'single' || role === 'assassin' ? 0.4 : 0.9,
    cooldownDiscipline: role === 'burst' || role === 'assassin' ? 1.35 : 1,
    retreatThreshold: tactics.retreatClearance,
    stationMode,
    lineFollowTarget: role === 'line',
  }
}

// 先锋僚机狙“威胁最大”索敌：以威胁度表为主，血量比例修正
export function threatScore(type: VirusType, hpRatio: number): number {
  return THREAT_RANK[type] * 10 + hpRatio * 8
}

// 理论 eDPS 预检（只用于参数粗校，禁止作为平衡结论）
// 2026-09-16 轮 3 收敛（w2/w9 超档，定稿）：旧 H=1.8 是 APK 时代单目标假设，deepDiag
// 实测 w2 单喷命中均值 3.3~7.4、w9 3.9~8.2 目标/发，公式系数虚低 ⇒ pair dev 全正。
// 收敛法（两把分离）：H 只进静态公式（真实战斗按 resolve 出的 dmg 缩放，与 H 无关），
// K 直接缩放真实输出 ⇒ 每轮迭代「K 按实测 dev 均值归零 + H 按锚点反观回拨」，
// 静态断言（形状/档锚/L1 面板）保持零残差、真实输出收敛到档位目标。终值：
// w2 H=5.2832、K=0.32693685（无 dot 项，K=1.8/H 精确恒等），真实 dev 均值 +0.7%；
// w9 H=5.6285、K=0.10148727（含 dot 项，dot 不随 H 放大故逐轮反解），真实 dev
// 均值 +1.7%，锚点 220.00% 四点全绿（reports/WEAPON_DEEP_20260916.md w2/w9 段）。
// 残差为场景本性（singleBoss 单目标 -10~-15%、集群场景 +5~+15%），结构性登记。
const pulseEdps = (hits: number) => (p: Params) => p.dmg / p.interval * hits + (p.dotDps ? p.dotDps * p.dotTtl * 0.5 : 0)
const beamEdps = (p: Params) => (p.dmg * p.hits) / p.interval * 1.3
// 轮 4（2026-09-16）：w13/w4 共享公式拆开——w4 保持 1.6、w13 按 K 反缩用 1.5295
const missileEdps = (hits: number) => (p: Params) => (p.dmg * p.count) / p.interval * hits

export const WINGMAN_DEFS: WingmanDef[] = [
  // ---- 2026-09-24 标定轮2 v2：强度线收益重构（用户定稿）----
  // 强度线语义 = 机制关键参数（间隔/半径/持续/冷却/蓄力/弹数/牵引……），**不承载伤害**
  // （伤害专属 wingPower 伤害线，两轨职能不重叠）。原 perRate 斜率 ~2-5%/级太弱
  // （「升级强度带来的收益也很小」），本轮全库 perRate 斜率整体加陡 ≈×2：
  // 间隔类 0.96-0.985 → 0.93-0.965、持续类 1.03-1.05 → 1.08、半径类 → 1.05、
  // w13 弹数 1.04 → 1.07、w11 蓄力 ramp/grow → 1.10/1.15、w17 蓄力 → 1.10。
  // 机制键不在静态 edps 锚的固定项里（curveAt 按 eL/e1 自动对消）→ 静态三闸门零影响；
  // 实战收益 = 更快打满 floor/ceil（满配更快达成）+ 逐级可感知的参数成长。
  // ---- 前期（180% 档）----
  { id: 'w1', name: '能量炮', desc: '左右交替发射反弹弹，炮弹不消失、场内留存（同屏上限内），每次碰撞均可造成伤害', archetype: 'bounce', sub: 'energy', unlockLevel: 10, color: '#7cffb2',
    role: 'stable', strengths: '窄屏覆盖、留存累积的持续输出（长关更强）', weakness: '单发偏弱、短关累积不足、怕高速散怪',
    tactics: { preferredRange: 300, preferredY: 0.8, retreatClearance: 56, alignmentWeight: 0.5, aimMode: 'intercept', projectileSpeed: 260 },
    milestones: [{ level: 2, label: '弹体增大', mult: { radius: 1.3 } }, { level: 5, label: '双联装', add: { count: 1 } }, { level: 11, label: '弹仓扩充', add: { maxAlive: 30 } },
      { level: 22, label: '高能反应堆', mult: { dmg: 1.2 } },
      { level: 32, label: '脉冲过载', mult: { dmg: 1.1 }, add: { maxAlive: 20 } },
      { level: 36, label: '反物质弹芯', mult: { dmg: 1.25 } }],
    // dmg 成长刻意放缓（perPower 1.10，其他武器 1.2）：w1 的强度来自留存弹累积（数量与节奏），
    // 而不是单发尖峰；1 级单发仍需能协助击杀前期病毒（L1-L10 病毒 40~100 HP 量级）
// base 伤害键 = APK 面板 L1（w1↔fu01）；interval 1.6s（一档启动变慢）
    // 2026-09-05 用户定稿：1 级同屏留存上限拉到 100 发（旧 10 发 16s 就满员停射，
    // 观感「发射时间太短」）——上限 ×10 后持续开火时间也 ×10，里程碑弹仓同步 ×10；
    // eDPS 预检的留存项系数 0.35 → 0.035（单颗留存弹单位役率随同屏密度摊薄），
    // 使「计算口径 × 参数」逐点恒等：全部档位锚/单调设置/APK 形状断言数值不变，而实际
    // 战斗中同屏弹幕量 ×10（性能项标记待真机验证）。
    // 2026-09-16 用户二次定稿：**同屏上限 100 不削**，唯一可调项是发射节奏——间隔
    // 1.6s → 2.2s（留存弹幕后续累积减缓，长关线性堆积的收益收敛；eDPS 直射项随间隔
    // 自动下降，留存项 0.035 不变；档位锚/曲线断言自动成立，偏差带由 deepDiag 重测）。
    // 2026-09-24 实战标定轮（L63 六机实测）：w1 实战 8.3M = 16.6× 单机主炮（39.0% 总占比），
    // 远超档位目标 190%。实战伤害由贴地板留存弹的反复命中主导 → hitFloorPct（反弹地板占初伤
    // 比例）是线性旋钮、decay 决定衰减斜率，二者均公式外自由键（档锚/曲线/面板零影响）。
    // 0.4→0.055、0.94→0.82。**算术勘误（2026-09-24 L65 复测）**：当时预测「交付 ≈×0.14」
    // 错把地板比（0.055/0.4）当总伤削减——正确口径是衰减级数和 Σdecay^n：旧 (0.94,0.4) ≈ 10.1，
    // 新 (0.82,0.055) ≈ 5.3，真实削减 ≈×0.52（地板只在 ~14 次反弹后截尾，贡献极小）。
    // L65 实测 15.1M = 6.5× 单机主炮（31.8%）≈ 预测 7.1×（16.6×0.52×0.82）✓ 交叉验证。
    // realMul 0.82→0.24（= 0.82 × 1.9/6.5，÷3.4 收敛到 190% 档）。「无限反弹 + 叠满」特性完整保留。
    base: { dmg: 32.2, interval: 2.2, count: 1, maxAlive: 100, speed: 260, radius: 14, decay: 0.82, hitFloorPct: 0.055 },
    perPower: { dmg: 1.05 }, perRate: { interval: 0.94, radius: 1.05, speed: 1.02 },
    floor: { interval: 0.45 }, ceil: { count: 2, radius: 22, maxAlive: 140 },
    // 留存反弹弹 eDPS 预检（仅参数粗校）：直射齐发 + 留存弹场均命中 ~0.05 次/秒 × 衰减均值 ~0.7
    // realMul 0.24（L65 实战标定，cap=100 口径）。2026-09-24 用户定稿「无限反弹 +
    // 无限叠加」：战斗侧 maxAlive 上限退役（weapons.updateBounceCannon），长战斗
    // 伤害随叠加线性走高（设计预期）——maxAlive 键自此仅剩 edps 预检语义，交付
    // 偏差仍由本系数吸收；若后续复测仍偏弱优先调本系数而非恢复上限。
    realMul: 0.24,
    edps: p => (p.dmg * p.count) / p.interval + p.dmg * p.maxAlive * 0.035 },
  { id: 'w2', name: '火焰喷射器', desc: '周期性对前方扇形区域造成一次脉冲伤害（前期清群）', archetype: 'pulse', sub: 'flame', unlockLevel: 20, color: '#ff9248',
    role: 'swarm', strengths: '近距清群', weakness: '射程短、需贴近',
    tactics: { preferredRange: 150, preferredY: 0.72, retreatClearance: 58, alignmentWeight: 0.25, aimMode: 'area' },
    milestones: [{ level: 2, label: '火焰加宽', mult: { arc: 1.25 } }, { level: 5, label: '喷射加速', mult: { interval: 0.82 } }, { level: 11, label: '高温核心', mult: { dmg: 1.25 } },
      { level: 22, label: '炎流加厚', mult: { dmg: 1.2 } },
      { level: 32, label: '纵深火舌', mult: { range: 1.15, arc: 1.12 } },
      { level: 36, label: '熔核爆发', mult: { dmg: 1.25 } }],
    // 2026-09-24 实战标定轮：w2 实战 985K = 1.97× 单机主炮（4.65%），档位目标 220% 偏弱。
    // range/arc 是公式外自由键（edps=pulseEdps 只看 dmg/interval）——射程 200→215、
    // 扇角 0.9→0.98（覆盖率 ≈×1.17），实战交付上调约 12~17% → 约 2.2× 达档。
    base: { dmg: 22, interval: 0.85, range: 215, arc: 0.98 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.94, range: 1.03, arc: 1.016 },
    floor: { interval: 0.4 }, ceil: { range: 300, arc: 1.5 }, realMul: 1.00, edps: pulseEdps(5.2832) }, // 标定轮2：上轮 range/arc 上调后预估达标（待复测）
  { id: 'w3', name: '激光炮', desc: '预警后以自身为中心发射全屏贯穿激光，多段伤害', archetype: 'beam', sub: 'laser', unlockLevel: 30, color: '#ff5252',
    role: 'line', strengths: '纵列贯穿、对齐爆发', weakness: '横向分散敌群',
    tactics: { preferredRange: 400, preferredY: 0.84, retreatClearance: 58, alignmentWeight: 0.72, aimMode: 'intercept' },
    milestones: [{ level: 2, label: '光束加宽', mult: { width: 1.4 } }, { level: 5, label: '快速充能', mult: { interval: 0.85 } }, { level: 11, label: '过载光束', mult: { dmg: 1.3 } },
      { level: 22, label: '光棱折射', mult: { dmg: 1.2 } },
      { level: 32, label: '集束炮管', mult: { width: 1.4, hits: 2 } },
      { level: 36, label: '零界贯穿', mult: { dmg: 1.25, width: 1.2 } }],
    // 2026-09-24 实战标定轮：w3 实战 3.3M = 6.6× 单机主炮（15.6%），档位目标 220% 明显超模。
    // 机制核查：引擎单轮总伤 = dmg×hits（保档锚必守恒，砍 hits+dmg 补偿不降反因过杀浪费减少而略升）、
    // telegraph 只延迟首跳不降充能频率 → 唯一有效公式外旋钮是 width。20→10（贯穿列减半）：
    // 覆盖敌人数与每敌光柱内停留跳数双重下降（超线性削减），实战交付预计 ≈×0.4~0.5 → 约 3×。
    // 「预警全屏贯穿」特性完整保留；实测如仍超标，再议机制层（如单跳同列命中数上限）。
    base: { dmg: 436.9, interval: 1.55, width: 10, hits: 3, telegraph: 0.5 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.93, width: 1.06 },
    floor: { interval: 1.0 }, ceil: { width: 36 }, realMul: 0.74, edps: beamEdps }, // 标定轮2：width 20→10 削后预估 ~2.97×/220%（待复测）
  { id: 'w4', name: '跟踪导弹', desc: '左右交替发射，锁定血量最多目标惯性追击，直击全额+爆炸减额', archetype: 'missile', sub: 'homing', unlockLevel: 40, color: '#c0a0ff',
    role: 'burst', strengths: '追踪爆发、Boss 杀手', weakness: '冷却长',
    tactics: { preferredRange: 420, preferredY: 0.84, retreatClearance: 60, alignmentWeight: 0.18, aimMode: 'area' },
    milestones: [{ level: 2, label: '爆炸扩张', mult: { aoe: 1.3 } }, { level: 5, label: '双联导弹', add: { count: 1 } }, { level: 11, label: '锁定增伤', mult: { dmg: 1.25 } },
      { level: 22, label: '弹头改型', mult: { dmg: 1.2, aoe: 1.15 } },
      { level: 32, label: '三联齐射', add: { count: 1 } },
      { level: 36, label: '战术核导弹', mult: { dmg: 1.3, aoe: 1.2 } }],
    // 2026-09-24 实战标定轮：回退早间「轮 1 平衡」提速（3494/1.45 → 5300/2.2，dmg/interval 守恒
    // → 档锚/曲线/面板零残差）。早间 buff 基于的 L10 仿真 dev −27.8% 信号已被实战推翻：
    // L63 实测 w4 = 4.6× 单机主炮（10.9%），高射速在 singleBoss 5% 限伤+令牌桶下交付超额；
    // 回退到 2.2s 慢速大弹后令牌桶欠利用回归 → 实战约 3.0×，贴合 225% 档的 Boss 杀手定位。
    base: { dmg: 5300, interval: 2.2, count: 1, aoe: 70, turn: 3.2 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.94, aoe: 1.04 },
    floor: { interval: 1.2 }, realMul: 0.75, ceil: { count: 2, aoe: 110 }, edps: missileEdps(1.6) }, // 标定轮2：提速回退后预估 ~3.0×/225%（待复测）
  // ---- 中前期（190% 档）----
  { id: 'w5', name: '浮游炮', desc: '四只浮游炮高速弹幕攻击最近目标，耗能后回主机充能', archetype: 'drone', sub: 'floater', unlockLevel: 50, color: '#b39ddb',
    role: 'stable', strengths: '自动索敌、稳定补刀', weakness: '爆发较低',
    tactics: { preferredRange: 400, preferredY: 0.84, retreatClearance: 56, alignmentWeight: 0.18, aimMode: 'area' },
    milestones: [{ level: 2, label: '弹药扩充', mult: { energy: 1.3 } }, { level: 5, label: '快速充能', mult: { recharge: 0.75 } }, { level: 11, label: '集中火力', mult: { dmg: 1.25 } },
      { level: 22, label: '僚机超频', mult: { dmg: 1.2, recharge: 0.85 } },
      { level: 32, label: '弹幕饱和', mult: { dmg: 1.15, count: 2 } },
      { level: 36, label: '浮游炮阵列', mult: { dmg: 1.25, energy: 1.3 } }],
    base: { dmg: 610, interval: 0.36, count: 4, energy: 5, recharge: 3, range: 320 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.965, energy: 1.06, recharge: 0.96 },
    floor: { interval: 0.24, recharge: 1.8 }, ceil: { energy: 9 },
    realMul: 0.83, // 标定轮2：首轮实测 3.0×/250%（dev 1.20）
    edps: p => (p.dmg * p.count) / p.interval * (p.energy / (p.energy + p.recharge)) * 1.289181613 },
  { id: 'w6', name: '先锋僚机狙', desc: '四只僚机主动出击猎杀威胁最大目标，耗能后回主机充能', archetype: 'drone', sub: 'seeker', unlockLevel: 60, color: '#4fc3f7',
    role: 'assassin', strengths: '猎杀高威胁目标', weakness: '返航空窗',
    tactics: { preferredRange: 410, preferredY: 0.84, retreatClearance: 58, alignmentWeight: 0.12, aimMode: 'area' },
    milestones: [{ level: 2, label: '延长出击', mult: { energy: 1.3 } }, { level: 5, label: '快速返航', mult: { recharge: 0.75 } }, { level: 11, label: '猎杀本能', mult: { dmg: 1.25 } },
      { level: 22, label: '刺杀指令', mult: { dmg: 1.2 } },
      { level: 32, label: '猎杀强化', mult: { dmg: 1.1 } },
      { level: 36, label: '斩首行动', mult: { dmg: 1.3 } }],
    base: { dmg: 1100, interval: 0.42, count: 4, energy: 5.5, recharge: 3.5, range: 400 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.965, energy: 1.06, recharge: 0.96 },
    floor: { interval: 0.26, recharge: 2.2 }, ceil: { energy: 9 },
    realMul: 0.67, // 标定轮2：首轮实测 3.6×/240%（dev 1.50，同族最强档超模最多）
    edps: p => (p.dmg * p.count) / p.interval * (p.energy / (p.energy + p.recharge)) * 1.151540435 },
  { id: 'w7', name: '双联增幅线', desc: '部署双装置连线，主武器子弹穿线增伤，连线灼烧附近病毒', archetype: 'boostline', sub: 'boostline', unlockLevel: 70, color: '#ffd54a',
    role: 'setup', strengths: '主武器增幅、区域控制', weakness: '依赖站位、部署后不可移动',
    tactics: { preferredRange: 340, preferredY: 0.72, retreatClearance: 62, alignmentWeight: 0.5, aimMode: 'intercept' },
    milestones: [{ level: 2, label: '延长持续', mult: { duration: 1.3 } }, { level: 5, label: '宽幅增幅线', mult: { gap: 1.3 } }, { level: 11, label: '增幅过载', mult: { boostPct: 1.3, lineDps: 1.2 } },
      { level: 22, label: '增幅共鸣', mult: { boostPct: 1.2, lineDps: 1.15 } },
      { level: 32, label: '超导增幅线', mult: { boostPct: 1.2, gap: 1.15, lineDps: 1.15 } },
      { level: 36, label: '奇点增幅', mult: { boostPct: 1.25, duration: 1.2 } }],
    base: { boostPct: 1.3, lineDps: 510700, duration: 6, cooldown: 9, gap: 120 },
    perPower: { lineDps: 1.1 }, perRate: { duration: 1.08, cooldown: 0.96, gap: 1.03 },
    floor: { cooldown: 5 }, ceil: { duration: 11, boostPct: 2.0, gap: 190 },
    // 线体灼烧 = 预算池均分（2026-09-05 收敛，见 weapons.updateBoostline / config.BOOSTLINE_BURN_SHARE）：
    // 每秒总灼烧 = lineDps × 0.25（按接触者均分），替代旧公式 lineDps × 2 × 覆盖比——
    // 旧公式是「每接触者全量 lineDps」爆炸口径的预检版；预检与运行时同源后，弱群不再秒蒸发。
    realMul: 0.48, // 标定轮2：L63-A 实测 4.61×/215%（dev 2.14，全库最高）；纯灼烧池口径（穿线增伤记主炮账下）
    edps: p => p.lineDps * BOOSTLINE_BURN_SHARE * (p.duration / p.cooldown) * 0.7339527928 },
  { id: 'w8', name: '电锯切割器', desc: '左右前方释放旋转电锯，高频多段持续伤害，耗尽回充', archetype: 'saw', sub: 'saw', unlockLevel: 80, color: '#a1887f',
    role: 'swarm', strengths: '近身高频持续、反冲锋', weakness: '需贴近、远程无能',
    tactics: { preferredRange: 140, preferredY: 0.74, retreatClearance: 44, alignmentWeight: 0.2, aimMode: 'area' },
    // 2026-09-04 死键修复：L11/L22/L36 的乘区曾打在基底没有的 dmg 键上（伤害键是
    // dps）——三个「伤害提升」台阶完全无效（测试注释曾现行承认）；改为 dps 键生效，
    // 倍率不变（1.3/1.2/1.25），只改变受作用键。
    milestones: [{ level: 2, label: '锯刃加宽', mult: { radius: 1.25 } }, { level: 5, label: '持久运转', mult: { duration: 1.35 } }, { level: 11, label: '超速锯刃', mult: { dps: 1.3 } },
      { level: 22, label: '熔切锯刃', mult: { dps: 1.2 } },
      { level: 32, label: '双锯回旋', add: { count: 1 } },
      { level: 36, label: '湮灭之锯', mult: { dps: 1.25, duration: 1.2 } }],
    // 2026-09-23 轮 10（用户「一大堆不够」）：电锯 radius 上调（base 58→78 / ceil 72→95），
    // 不在 edps 公式内（edps=dps×count×(duration/cooldown)×1.34685）→ 档位锚零残差；
    // 扩大旋转覆盖兜住 fastMobs 快怪（原半径 L80 被里程碑顶到 ceil 72 仍打空冲过去的怪）。
    // dev 画像均值 −6.2% 收进档位。dps/duration/cooldown/count 不动。
    base: { dps: 8700, radius: 78, duration: 4.4, cooldown: 6.5, count: 2 },
    perPower: { dps: 1.2 }, perRate: { radius: 1.05, duration: 1.08, cooldown: 0.96 },
    floor: { cooldown: 4 }, ceil: { radius: 95, duration: 5.9 },
    realMul: 1.30, // 标定轮2：L63-A 实测 1.96×/255%（dev 0.77）——轮10 半径上调后仍偏弱，小幅补
    edps: p => p.dps * p.count * (p.duration / p.cooldown) * 1.346852220 },
  // ---- 中期（200% 档）----
  { id: 'w9', name: '酸液喷射器', desc: '扇形喷射+酸液 DoT（刷新不叠加），酸蚀降低病毒防御', archetype: 'pulse', sub: 'acid', unlockLevel: 90, color: '#9ccc65',
    role: 'swarm', strengths: '持续侵蚀、削弱硬目标', weakness: '即时爆发低',
    tactics: { preferredRange: 170, preferredY: 0.74, retreatClearance: 58, alignmentWeight: 0.25, aimMode: 'area' },
    milestones: [{ level: 2, label: '酸液加宽', mult: { arc: 1.25 } }, { level: 5, label: '腐蚀深化', mult: { shred: 1.5 } }, { level: 11, label: '剧毒核心', mult: { dotDps: 1.35 } },
      { level: 22, label: '强酸配方', mult: { dotDps: 1.2, shred: 1.25 } },
      { level: 32, label: '加量喷射', mult: { dmg: 1.15, range: 1.12 } },
      { level: 36, label: '王水核心', mult: { dotDps: 1.3, shred: 1.35 } }],
    base: { dmg: 70.44, interval: 1.0, range: 210, arc: 0.9, dotDps: 14.83, dotTtl: 6, shred: 0.12 },
    perPower: { dmg: 1.2, dotDps: 1.2 }, perRate: { interval: 0.94, range: 1.03, dotTtl: 1.08 },
    floor: { interval: 0.45 }, realMul: 1.92, ceil: { range: 300, arc: 1.5, dotTtl: 8, shred: 0.15 }, edps: pulseEdps(5.6285) }, // 标定轮2：L63-A 实测 1.15×/220%（dev 0.52，DoT 交付远低于公式假设）
  { id: 'w10', name: '时间缓滞场', desc: '前方部署力场，范围内持续高频伤害并大幅减速', archetype: 'field', sub: 'slowfield', unlockLevel: 100, color: '#7986cb',
    role: 'control', strengths: '区域封锁、节奏控制', weakness: '直接爆发低',
    tactics: { preferredRange: 320, preferredY: 0.78, retreatClearance: 60, alignmentWeight: 0.3, aimMode: 'area' },
    milestones: [{ level: 2, label: '力场扩张', mult: { radius: 1.25 } }, { level: 5, label: '深度迟滞', mult: { slowPct: 1.1 } }, { level: 11, label: '撕裂力场', mult: { dps: 1.35 } },
      { level: 22, label: '凝滞力场', mult: { slowPct: 1.1, radius: 1.08 } },
      { level: 32, label: '复合力场', mult: { dps: 1.2, duration: 1.1 } },
      { level: 36, label: '时间奇点', mult: { slowPct: 1.15, radius: 1.12 } }],
    base: { dps: 27723.47, slowPct: 0.42, radius: 115, duration: 4.5, cooldown: 10 },
    perPower: { dps: 1.2 }, perRate: { duration: 1.08, cooldown: 0.94, radius: 1.05 },
    floor: { cooldown: 5 }, ceil: { duration: 9, radius: 200, slowPct: 0.6 },
    // 时间缓滞场的静态 eDPS 只计力场伤害：slowPct 属控场口径（曲线对齐 APK 伤害形状
    // 需要 edps 全线性于伤害键；控场价值由武器评分/实测另计）
    realMul: 2.08, // 标定轮2：L64 实测 0.95×/200%（dev 0.48；L63-A 0.30 更低，取干净局）。控场价值另计，纯伤害补到档
    edps: p => p.dps * (p.duration / p.cooldown) * 2.5 },
{ id: 'w11', name: '地狱塔', desc: '锁定场上当前血量最高的病毒持续灼烧，伤害随时间无限叠加，目标死亡前不转火，切换目标后重新蓄力', archetype: 'tower', sub: 'helltower', unlockLevel: 110, color: '#ff7043',
    role: 'assassin', strengths: '斩首最高血目标、越打越疼', weakness: '单体独攻、换目标掉蓄力',
    tactics: { preferredRange: 430, preferredY: 0.84, retreatClearance: 58, alignmentWeight: 0.6, aimMode: 'intercept' },
    milestones: [{ level: 2, label: '熔炉点火', mult: { ramp: 1.5 } }, { level: 5, label: '热力激增', mult: { grow: 2 } }, { level: 11, label: '熔核注入', mult: { dps: 1.15 } },
      { level: 22, label: '聚变爆发', mult: { ramp: 2.5 } },
      { level: 32, label: '超新星熔炉', mult: { grow: 3 } },
      { level: 36, label: '湮灭炉心', mult: { ramp: 1.5, dps: 1.5 } }],
// 2026-09-08 用户定稿（reports/HELLTOWER_20260908.md）：锁定「场上当前剩余越高」目标
    // （world.highestHpVirus），目标存活期间锁定不放、死亡当帧重锁、蓄力归零重蓄。
    // 持续伤害 dps(t) = p.dps × (1 + p.ramp·t + p.grow·t^1.5)：线性与幂项叠加，t 为
    // 对该目标的连续灼烧秒数——**无上限、无限叠加**（2026-09-10 用户二次定稿：恢复与
    // 能量炮同构的「启动慢、伤害随时间叠加」形态，只是单元化 + 无限）。Boss 的重
    // 盒仍然由全局「单发限伤 5% + 12%/s 秒级令牌桶」兜住；换目标即重蓄。
    // 火力线升 base.dps（进 APK 曲线）；强度线放大 ramp/grow——更短蓄到更高。
    // 2026-09-08 数值收敛历史（报告 §5）：base 22000→16000 加 10s 封顶被证明无效——
    // 解决后 L110 经济档 t0≈103 万/秒（级联曲线放大 ~65），Boss 战被令牌桶钳在 1.14M，
    // 用户仍觉「跟之前没区别、伤害太高」。
// 2026-09-10 二次收敛（§5.4）：base 重定 3500 + 增长放缓（ramp 0.04 / grow 0.006）
    // ——消除「解算级以上怪物」（L110 econ 旧 t≈1M/s）并给出「慢启动+缓叠加」形态；
    // L110 econ 实测 bossDps ≈ 401,350 ≈ w1 能量炮 346,585（+16% 同档，§5.4 对照表）。
    // 2026-09-16 轮 3b：静态采点 t=4→10.15（旧 t=4 远低于实战连续灼烧——deepDiag
    // 实测塔单目标常烧 9-11s，静态公式低估 → 真实 dev +12~45%）；t 只进静态公式，
    // 真实输出由 K 缩放（K 0.0104068118→0.00785704 反缩，档锚逐点零残差）。收敛后
    // 实测 dev −17.0~+44.7：群战（fastMobs/pressure）回落带内、singleBoss +44.7
    // 结构性登记——塔锁高血目标吃满 12%/s 秒级令牌桶、主伤被桶挤空（桶为全局规则），
    // 该偏移与 K 无关、不影响真实胜率（同 w1 留存弹流口径，报告 w11 段）。
    // 2026-09-17 用户反馈「110 打了半小时」+ 探针实测：当前 3500/0.04/0.006 对 L110
    // healer Boss（自愈 6%/s ≈ 43.8万/s）完全磨不动——塔+主炮合计 23.5万/s 净输出
    // 为负，Boss 永远不死（探针 10/10 timeout）。定稿提速：base 5200（+48.6%）、
    // ramp 0.09（×2.25）、grow 0.014（×2.33）——首 10s 后 dps(t) 即超 2.3×，30s
    // 后超 3.3×，对自愈 Boss 从「磨不动」变「180s 内可磨穿」；K 同步 0.00785704→
    // 0.00357597（K×e1 守恒 ≈ 0.00357597×5600.07 = 0.00785704×12304.3，静态四断言
    // 零残差不变）。由用户终审、登记联动清单（计划 Step 1）。
    // 2026-09-23 轮 7（用户「w11 得提高叠加速度」）：把叠加**斜率**整体抬起来——
    // ramp 0.09→0.12（线性项 +33%）、grow 0.014→0.012（幂项 −14%），形态由「越晚越陡」
    // 略向「前段更快」偏移，再配档位 220→230（+4.5%）补齐 t<4s 的相对缺口：
    //   相对旧曲线的倍率（同档归一后、刚解锁档）：t=2 ≈0.99、t=5 ≈1.02、t=10.15 =1.045（档位）、
    //   t=30 ≈1.04 —— 全程非负；**蓄力到 2×/3× 所需时间 7.75s→6.63s、14.04s→12.33s
    //   （−14.5%/−12.1%）**。注意 ramp/grow 会被强度线 perRate 幂与**里程碑乘区**（L2×1.5 /
    //   L5×2 / L22×2.5 / L32×3 / L36×1.5）同时放大，故高强度段提速更明显（−19~−21%）——
    //   复算时必须走 resolveWingman，不能只用 perRate 幂展开（轮 7 收尾自检踩过）。
    // 静态档位只由「K × 括号(1)」决定（edps 采样点仍是 t=10.15，与实战单目标 9~11s 同源），
    // 故 K 按 ×(230/220)×(2.366217/2.606043) 重锚回 230.00%（见 WING_PANEL_K 注释）。
    // 注意：档位只加 4.5% —— 轮 6 已登记「加值不解决薄血快怪场景的弱群结构性」（其
    // Boss 画像已 +44.7% 超档），故本轮不做大额加值，只交付斜率与档位的双小幅修正。
    // 2026-09-28 轮 10（用户新定稿，取代轮 6/7 的「不大额加值」登记）：单体系整体上调
    // 档位 230→255（+10.9%）、叠加提速 ramp 0.12→0.15（线性项 +25%，蓄到 2× 需时
    // 6.63s→5.68s 刚解锁档），并新增「熔蚀」机制——每 2s 按目标最大生命 searPct 结算
    // 一次直伤（searPct 0.4% 起、perRate.searPct 1.05 随强度线幂成长，用户点名跟强度
    // 挂钩，同 w15 无敌 perRate 的机制键族先例）。熔蚀修「启动慢」：前期灼烧蓄力低时
    // 由熔蚀承担主要增量；对 Boss 的总输出仍被秒级令牌桶封顶（时长地板不变）。行为层
    // 见 weapons.updateTower；edps 静态公式不含熔蚀（档内机制增强口径）。
    base: { dps: 5200, ramp: 0.15, grow: 0.012, searPct: 0.004 },
    perPower: { dps: 1.2 }, perRate: { ramp: 1.10, grow: 1.15, searPct: 1.05 },
    realMul: 1.43, // 标定轮2：L63-A 实测 1.61×/230%（dev 0.70，单体叠层机制群战交付低）
    edps: p => p.dps * (1 + p.ramp * 10.15 + p.grow * Math.pow(10.15, 1.5)) },
  { id: 'w12', name: '泡泡机', desc: '发射缓升泡泡粘连途经病毒，顶端大范围爆炸', archetype: 'bubble', sub: 'bubble', unlockLevel: 120, color: '#80deea',
    role: 'control', strengths: '聚怪位移、群体爆发', weakness: '延迟高、怕漏网',
    tactics: { preferredRange: 300, preferredY: 0.78, retreatClearance: 58, alignmentWeight: 0.4, aimMode: 'area' },
    milestones: [{ level: 2, label: '泡泡增大', mult: { radius: 1.3 } }, { level: 5, label: '粘连强化', add: { maxCatch: 2 } }, { level: 11, label: '剧烈爆炸', mult: { dmg: 1.3, aoe: 1.2 } },
      { level: 22, label: '大型气泡', mult: { dmg: 1.25, radius: 1.1 } },
      { level: 32, label: '粘性爆浆', mult: { aoe: 1.25, maxCatch: 1 } },
      { level: 36, label: '巨型肥皂泡', mult: { dmg: 1.3, radius: 1.15, aoe: 1.15 } }],
    // 2026-09-07 面板重锚：APK fu13 L1=24800000 为原版「整关级」数值，移植到引擎
    // 关卡血量体系后 L110 单发 = 5.11e8 ≈ 整关预算（1.92e7）的 26.6 倍（实测「一炮全灭」）。
    // 重锚 base=58000（÷428）→ L120 单发降到 1.19e6 ≈ 预算 6.2%、≈23 只 baseHp 普怪（2026-09-08 v14 顺延 +10）；
    // APK 逐级相对形状/milestones/perPower 全不动，武器曲线形状断言（weaponMapCheck
    // 断言一）仍以 fu13 对照，L1 绝对锚以重锚例外登记
    base: { dmg: 58000, interval: 4.5, radius: 34, aoe: 170, maxCatch: 5, speed: 90 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.94, radius: 1.05, aoe: 1.04 },
    floor: { interval: 2.2 }, ceil: { radius: 60, aoe: 220, maxCatch: 6 },
    realMul: 1.72, // 标定轮2：L63-A 实测 1.27×/220%（dev 0.58）——面板重锚后「一炮全灭」的整关级量未兑现，补
    edps: p => (p.dmg * Math.min(3, p.maxCatch)) / p.interval * 1.244866580 },
  { id: 'w13', name: '蜂群导弹', desc: '周期发射十发必定命中的诱导导弹，丢失目标则原地盘旋', archetype: 'missile', sub: 'swarm', unlockLevel: 130, color: '#e1bee7',
    role: 'stable', strengths: '必定命中、稳定覆盖', weakness: '单发伤害低',
    tactics: { preferredRange: 400, preferredY: 0.84, retreatClearance: 58, alignmentWeight: 0.15, aimMode: 'area' },
    milestones: [{ level: 2, label: '蜂群扩充', add: { count: 2 } }, { level: 5, label: '快速装填', mult: { interval: 0.85 } }, { level: 11, label: '爆裂蜂群', mult: { dmg: 1.3 } },
      { level: 22, label: '蜂群增殖', add: { count: 2 } },
      { level: 32, label: '蜂巢引擎', mult: { dmg: 1.15, interval: 0.9 } },
      { level: 36, label: '蜂群风暴', add: { count: 3 }, mult: { dmg: 1.2 } }],
    base: { dmg: 1251.77, interval: 3.2, count: 7, aoe: 64, turn: 4.5 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.93, count: 1.07 },
    floor: { interval: 1.6 }, realMul: 0.78, ceil: { count: 13 }, edps: missileEdps(1.529484) }, // 标定轮2：L64 实测 3.40×/265%（dev 1.28）
  // ---- 中后期（210% 档）----
  { id: 'w14', name: '黑洞发生器', desc: '左右交替发射弹射体，两体相遇生成黑洞：牵引绕行+向心增伤', archetype: 'blackhole', sub: 'blackhole', unlockLevel: 140, color: '#7e57c2',
    role: 'control', strengths: '群体禁锢、持续撕扯', weakness: '成型慢、位置随机',
    tactics: { preferredRange: 330, preferredY: 0.78, retreatClearance: 60, alignmentWeight: 0.25, aimMode: 'area' },
    milestones: [{ level: 2, label: '引力增强', mult: { pull: 1.3 } }, { level: 5, label: '事件视界', mult: { radius: 1.25 } }, { level: 11, label: '奇点撕扯', mult: { dps: 1.35 } },
      { level: 22, label: '质量坍缩', mult: { dps: 1.2, radius: 1.1 } },
      { level: 32, label: '双星系统', mult: { duration: 1.15, pull: 1.2 } },
      { level: 36, label: '引力井', mult: { dps: 1.25, radius: 1.15 } }],
    // 2026-09-23 轮 8（用户「黑洞没那么毁天灭地」）：档内机制增强三连——
    //   ① 牵引 72→95（+32%，吸怪更狠）、半径 110→135 / ceil 150→190（+23%/+27%）；
    //   ② 核心成型提速：BLACKHOLE_CORE_SPEED 240→300、ARM 0.9→0.6（worldTypes）；
    //   ③ 成型点锚定敌群：双核武装后整体向最高血目标缓移（weapons.updateBlackholes），
    //      修「发射者后退 → 黑洞跟着在屏幕下方成型」的落点漂移。
    //   档位 230→250 由 K 线性重锚承担（dps/coreDmg 公式键零动，pull/radius 均为
    //   edps 公式外自由键——静态四锚点零残差，duration/cooldown 不动避免夹取破坏等比）。
    base: { dps: 25468.32, coreDmg: 41300, pull: 95, radius: 135, duration: 4, cooldown: 10 },
    perPower: { dps: 1.2, coreDmg: 1.2 }, perRate: { duration: 1.05, cooldown: 0.96, radius: 1.03 },
    floor: { cooldown: 5 }, ceil: { duration: 8, radius: 190 },
    // 2026-09-16 轮 3b：静态多目标系数 2.2/3→10.6460/14.5174——旧系数远低于真实
    // 命中数（敌群被黑洞吸入后持续影响向心圈伤，deepDiag 实测多目标命中远超理论值）
    // 导致真实 dev +6~41%；系数只进静态公式，真实输出由 K 缩放（K 0.00132175850
    // →0.00027314 反缩，档锚逐点零残差）。收敛后实测 dev −42.6~+33.5：群战
    // （fastMobs/mechanicMix/pressure）回落带内或略高、singleBoss −26~−43
    // 结构性登记——黑洞成型慢（双弹相遇且被限伤）单目标场景天然低命中，
    // 该偏移与 K 无关、需玩法场景（报告 w14 段）。
    realMul: 2.90, // 标定轮2：L64 实测 0.75×/250%（dev 0.30，全库最低；L63-B 0.57）。轮8 机制三连仍不够，伤害大补；牵引聚怪对全队有外溢价值，实际收益会高于账面
    edps: p => (p.dps * p.duration * 10.6460 + p.coreDmg * 14.5174) / p.cooldown },
  { id: 'w15', name: '圣光庇护', desc: '受撞时耗能反击并重弹未击杀者（弹开可传递衰减），主机短暂无敌', archetype: 'reactive', sub: 'sanctuary', unlockLevel: 150, color: '#fff9c4',
    role: 'defense', strengths: '受击保底、反伤弹反', weakness: '不主动输出、吃触发',
    tactics: { preferredRange: 260, preferredY: 0.78, retreatClearance: 46, alignmentWeight: 0.2, aimMode: 'area' },
    // 2026-09-23 轮 7（用户「w15 的无敌时间太长，得砍，至少让它跟强度挂钩」）：
    // 根因是**旧 cap 语义**——ceil.invincible=3 只在里程碑**之前**钳制，而三个无敌里程碑
    // （L5 ×1.4 / L22 ×1.2 / L36 ×1.3 = ×2.184）后置穿透，rate 满级实际无敌 6.55s，
    // 而同一条强度线把充能压到 3.6s → 事实永久无敌（真机「打不死」反馈）。
    // 三条修正（**纯防御向削减，伤害键 dmg 一律不动**，故静态档位 280% 与两口径实测
    // DPS 逐值不变——edps = dmg/recharge 不含无敌项）：
    //   ① 上限变权威：ceil.invincible 3 → 2.5 且 capAfterMilestone=true（里程碑后再钳）；
    //   ② 底值下调：base.invincible 1.5 → 1.2（L1 从 1.5s 收到 1.2s）；
    //   ③ 强度线斜率放缓：perRate.invincible 1.05 → 1.02（仍**与强度线挂钩**，只是更缓）。
    // 里程碑同步收紧（1.4/1.2/1.3 → 1.2/1.15/1.2），改后阶梯（实测 resolveWingman）：
    //   强度 1 → 1.20s｜5 → 1.56s｜11 → 1.76s｜22 → 2.50s(封顶)｜36+ → 2.50s(封顶)
    // 对照改前：1.50｜2.55｜3.42｜5.04｜6.55 —— 高段砍掉 62%，且充能 3.6s 下不再无缝。
    milestones: [{ level: 2, label: '圣光充能', mult: { recharge: 0.8 } }, { level: 5, label: '延长庇护', mult: { invincible: 1.2 } }, { level: 11, label: '神圣惩戒', mult: { dmg: 1.4 } },
      { level: 22, label: '圣光护体', mult: { invincible: 1.15, recharge: 0.9 } },
      { level: 32, label: '神圣新星', mult: { dmg: 1.3, knockback: 1.3 } },
      { level: 36, label: '天使降临', mult: { dmg: 1.4, invincible: 1.2 } }],
    // knockback 320：与强度线挂钩（perRate.knockback 1.03）+ 里程碑 ×1.3；**体型系数**在
    // weapons.knockUpVirus 统一乘入（tier6 Boss 0.62 → 与 pull 抗性 0.2 叠乘后≈12.5%）。
    // 轮 10 说明：圣光是防御/弹反武，dev −24.6% 偏低属设计预期（静态 edps 不含免伤/弹反
    // 生存价值，balance.js ANCHOR_EXEMPT 已豁免其 4 点档锚；tests.ts#213 仍锚死 edps==档位，
    // 故不能靠改 dmg/recharge 提 dev——会破锚）。其 280% 档位对应无敌+击退+弹反的生存价值，
    // 非 DPS。本轮不动 w15 伤害键（见对话记录：用户「数值不够」多源于主炮后期塌陷与 w8/w17）。
    base: { dmg: 2600000, invincible: 1.2, recharge: 10, knockback: 320 },
    perPower: { dmg: 1.2 }, perRate: { invincible: 1.04, recharge: 0.93, knockback: 1.06 },
    floor: { recharge: 5 }, ceil: { invincible: 2.5 }, capAfterMilestone: true,
    realMul: 1.30, // 标定轮2：L64 实测 2.15×/280%（dev 0.77）——防御向生存价值另计，伤害小幅补；不动 dmg 键（280% 静态锚与 ANCHOR_EXEMPT 语义不变）
    edps: p => p.dmg / p.recharge * 1.227720 },
  { id: 'w16', name: '连锁闪电', desc: '锁定最大体型目标留闪电球，向更小体型传导（打断/停滞/死亡引爆）', archetype: 'chain', sub: 'arc', unlockLevel: 160, color: '#fff176',
    role: 'control', strengths: '克制分裂群、打断技能', weakness: '单体上限低',
    tactics: { preferredRange: 330, preferredY: 0.78, retreatClearance: 62, alignmentWeight: 0.2, aimMode: 'area' },
    milestones: [{ level: 2, label: '增加传导', add: { jumps: 1 } }, { level: 5, label: '麻痹延长', mult: { stun: 1.3 } }, { level: 11, label: '雷暴扩散', mult: { range: 1.3 }, add: { jumps: 2 } },
      { level: 22, label: '聚焦雷暴', mult: { dmg: 1.2, stun: 1.15 } },
      { level: 32, label: '闪电链风暴', add: { jumps: 1 }, mult: { dmg: 1.15 } },
      { level: 36, label: '神罚之雷', mult: { dmg: 1.3, range: 1.15 } }],
    // 2026-09-23 轮 8（用户「闪电是废物…本质单体」）：① 档位 275→300（K 线性重锚）；
    // ② interval 1.9→1.6（floor 0.8→0.672 保持同一夹取点 → 全档等比，档锚零残差）——
    //    单发伤害按 K 等比回收，净输出恰 = 档位比 +9.1%，但传导/打断/死亡引爆的
    //    触发频率 +19%（链式武器的手感价值在频率不在单发）；
    // ③ 真实传导衰减 0.5→0.7（weapons.fireChain CHAIN_FALLOFF，群体总量 +43%，
    //    edps 预检公式保持 0.5 系数不动——它是档位锚定义式，见该处注释）；
    // ④ stun 0.5→0.7、blast 90→110（公式外自由键，控制价值上调）。
    base: { dmg: 8800, interval: 1.6, jumps: 4, range: 230, stun: 0.7, blast: 110 },
    perPower: { dmg: 1.2 }, perRate: { interval: 0.94, range: 1.04 },
    floor: { interval: 0.672 }, ceil: { jumps: 5, range: 260 },
    realMul: 0.83, // 标定轮2：L64 实测 3.62×/300%（dev 1.21；L63-B 核弹局 1.68 虚高不取）
    edps: p => (p.dmg * (1 + p.jumps * 0.5)) / p.interval },
  // ---- 后期（220% 档 / 特例）----
  { id: 'w17', name: '激光利刃', desc: '移动时持续细刃，停积蓄力强化宽度伤害，移动时释放（妖梦式）', archetype: 'blade', sub: 'blade', unlockLevel: 170, color: '#e0f7fa',
    role: 'single', strengths: '操作上限高、蓄力爆发', weakness: '吃玩家节奏',
    tactics: { preferredRange: 340, preferredY: 0.8, retreatClearance: 56, alignmentWeight: 0.6, aimMode: 'intercept' },
    milestones: [{ level: 2, label: '剑气加宽', mult: { width: 1.3 } }, { level: 5, label: '快速蓄力', mult: { chargeRate: 1.4 } }, { level: 11, label: '居合奥义', mult: { dmg: 1.35 } },
      { level: 22, label: '连斩蓄力', mult: { chargeRate: 1.2, dmg: 1.15 } },
      { level: 32, label: '斩影领域', mult: { dmg: 1.2, maxWidth: 1.15 } },
      { level: 36, label: '无想的一闪', mult: { dmg: 1.3, maxWidth: 1.2 } }],
    // 2026-09-23 轮 10（用户「单体要补」）：激光利刃 width/maxWidth 上调（10→16 / 60→95），
    // 不在 edps 公式内（edps=dps+dmg×chargeRate×0.3146）→ 档位锚零残差；利刃命中更可靠，
    // singleBoss 画像 dev −2.2% 收进档位（含 L10 最差 −23.5 一并改善）。dps/dmg/chargeRate 不动。
    base: { dps: 75578.63, dmg: 340000, width: 16, maxWidth: 95, chargeRate: 1.15, maxCharge: 4 },
    perPower: { dps: 1.2, dmg: 1.2 }, perRate: { chargeRate: 1.10, maxWidth: 1.06 },
    ceil: { maxWidth: 110, maxCharge: 4 },
    realMul: 1.05, // 标定轮2：L64 实测 2.94×/310%（dev 0.95）——轮10 宽度上调后已入带
    edps: p => p.dps + p.dmg * p.chargeRate * 0.3145995 },
  { id: 'w18', name: '核弹发射器', desc: '长间隔全屏打击：小怪百分比+多段，Boss 固定伤害吃限伤；沉默封技能（击杀不抑制亡语）', archetype: 'nuke', sub: 'doom', unlockLevel: 180, color: '#ff5252',
    role: 'burst', strengths: '全屏清场、机制压制', weakness: '冷却极长',
    tactics: { preferredRange: 400, preferredY: 0.84, retreatClearance: 58, alignmentWeight: 0.15, aimMode: 'area' },
    milestones: [{ level: 2, label: '当量提升', mult: { dmg: 1.3 } }, { level: 5, label: '快速装填', mult: { interval: 0.85 } }, { level: 11, label: '末日审判', mult: { pct: 1.3, silence: 1.4 } },
      { level: 22, label: '增程再入', mult: { dmg: 1.25, pct: 1.1 } },
      { level: 32, label: '热核弹头', add: { waves: 1 }, mult: { dmg: 1.3 } },
      { level: 36, label: '究极湮灭', mult: { dmg: 1.3, pct: 1.2 } }],
    base: { dmg: 545598, pct: 0.4, waves: 3, silence: 3, interval: 15 },
    perPower: { dmg: 1.2, pct: 1.04 }, perRate: { interval: 0.93, silence: 1.06 },
    floor: { interval: 9 }, ceil: { pct: 0.8, silence: 5 },
    realMul: 1.00, // 标定轮2：核弹全屏特例（L63-B 31.9×，清场 ult 定位不做档位收敛），保持现网当量
    edps: p => (p.dmg * p.waves) / p.interval * 2 },
]

export const WINGMAN_IDS: string[] = WINGMAN_DEFS.map(d => d.id)

export function wingmanDef(id: string): WingmanDef {
  const def = WINGMAN_DEFS.find(d => d.id === id)
  return def || WINGMAN_DEFS[0]
}

// 当前存档下某武器的解析参数（v12：读该武器独立双线）
export function wingmanParams(id: string, save: SaveData): Params {
  const t = wingTracksOf(save, id)
  return resolveWingman(wingmanDef(id), t.dmg, t.rate)
}
