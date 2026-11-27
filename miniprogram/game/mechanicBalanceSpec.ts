// Phase 4：机制平衡规格表（spec Phase 4 MechanicBalanceSpec）——每种病毒机制的
// 预警/生效/冷却/反制/威胁权重/同屏并发/Boss 抗性的单一事实源，供 Phase 5 Boss
// 技能调度、威胁模型校准与平衡报告引用。
// 口径：
// - telegraphMs/activeMs/cooldownMs 与 VIRUS_ABILITY_PROFILES 同步（测试固化一致性）；
//   例外：berserk 狂暴为阈值触发、不进能力状态机预警，其预警来自行为层一次性蓄力
//   BERSERK_RAGE_TELEGRAPH_MS；slow 迟滞脉冲有预警（0.6s），非不可闪避。
// - maxConcurrent：world.updateViruses 的世界级同屏并发门（0 = 无专项限制，仅受
//   ALIVE_CAP 总量约束）；分裂代际衰减（fan）在注释标注；charger 同屏冲锋门已整体
//   移除（2026-09-16，见 charger 条目）。
// - bossResist：Boss 衔级对该机制主导抗性的衰减系数（MECHANIC_RESIST.boss；
//   1 = 无衰减，0 = 免疫）。治疗/吸血类不走抗性（受治疗总量闸约束），记 1。
// - undodgeable：§1.1 第 13 条同帧叠加禁令覆盖的不可闪避机制（无预警、每帧连续
//   施加的玩家侧效果），同帧至多放行一种（world 按帧奇偶轮换）。
import {
  BERSERK_RAGE_TELEGRAPH_MS, THREAT_RANK,
} from './config'
import { VirusType } from './types'
import { VIRUS_ABILITY_PROFILES } from './virusAbilities'

export interface MechanicBalanceSpec {
  telegraphMs: number
  activeMs: number
  cooldownMs: number
  counterplay: string[]
  threatWeight: number      // THREAT_RANK（Phase 6A 实测校正排序，1~10）
  maxConcurrent: number     // 世界级同屏并发门；0 = 无专项限制
  bossResist: number        // Boss 衔级主导抗性衰减系数（MECHANIC_RESIST.boss 同源）
  undodgeable?: boolean     // §1.1 第 13 条同帧叠加禁令覆盖
  notes?: string
  // Boss 遭遇战技能块（Phase 5）：Boss 衔级专属技能与病毒本体机制差异显著时记录于此；
  // telegraphMs/cooldownMs 与 BOSS_ENCOUNTERS 逐值同步（测试固化）。
  bossSkill?: { label: string; telegraphMs: number; cooldownMs: number; counterplay: string[]; notes?: string }
}

const spec = (
  type: VirusType,
  counterplay: string[],
  maxConcurrent = 0,
  bossResist = 1,
  extra: { telegraphMs?: number; activeMs?: number; undodgeable?: boolean; notes?: string; bossSkill?: MechanicBalanceSpec['bossSkill'] } = {},
): MechanicBalanceSpec => {
  const p = VIRUS_ABILITY_PROFILES[type]
  return {
    telegraphMs: extra.telegraphMs ?? Math.round(p.telegraph * 1000),
    activeMs: extra.activeMs ?? Math.round(p.duration * 1000),
    cooldownMs: Math.round(p.cooldown * 1000),
    counterplay,
    threatWeight: THREAT_RANK[type],
    maxConcurrent,
    bossResist,
    undodgeable: extra.undodgeable,
    notes: extra.notes,
    bossSkill: extra.bossSkill,
  }
}

export const MECHANIC_BALANCE_SPECS: Record<VirusType, MechanicBalanceSpec> = {
  normal: spec('normal', ['走位清边', '群速包抄提前拆散队伍'], 0, 1, { notes: '2026-09-04 群速 AI：150px 内≥2 只同类，组群 +12% 移速/只（含自身）' }),
  fast: spec('fast', ['提前量侧移', '利用边界反弹节奏'], 0, 1),
mid: spec('mid', ['冲击波只改阵型不掉血，利用恢复窗口输出'], 2, 1, { notes: 'midSlot：同屏 telegraph+active ≤2；cd 普通 3s/精英+ 2s（2026-09-04）；2026-09-15 批 C：效果半径统一 = range 表（240 全衔级）；2026-09-16 用户定稿：冲击力随体型增加 = 155×(r/42 基准)×(1−d/range)，普通 42px=155、Boss 92.4px≈341' }),
  split: spec('split', ['子体展开保护 0.35s 内拉开距离', '逐个击破控制同屏只数'], 0, 1, { notes: '分裂为启动；子体碰撞有 SPLIT_CHILD_UNFOLD_MS 保护；分裂数按衔级 4/5/6（splitCountOf）；2026-09-16 复核：后代总血量 = 母体 ×1.5 均分（1/1.5 折算，长期已实现、无代码语义变化）' }),
  track: spec('track', ['大角度变向甩尾（转向速率有上限）', '首次锁定有"追踪!"提示'], 0, 1, { notes: '侦测 160 范围；追逐速度 fast×{0.7,0.8,0.9,1.0} 按等级（2026-09-04）；2026-09-16 复核确认：追踪为被动 profile、cd = 0（本就无冷却可取消，行为无变化）' }),
  slow: spec('slow', ['脉冲预警 0.6s 内退出范围', '减速 2.6s 移速 ×0.4'], 0, 0.3, { notes: '2026-09-04 重规整：贴身光环移除（不再是不可闪避机制）；2026-09-16 用户「全面小幅提升范围和时间」：命中减速 2s→2.6s、范围 170/200/250/300 → 210/240/280/340；脉冲 cd 3s（精英+ 2.5/2/2）；Boss/小Boss 遭遇战读 SLOW_RANGE_BY_RANK 全档（2026-09-15 批 B）；bossResist 随 MECHANIC_RESIST 强化（2026-09-24：0.5→0.3）' }),
  healer: spec('healer', ['优先集火打断治疗链', '同屏治疗总量闸压垮多 healer'], 0, 1, { notes: 'heal 技能 cd 2s（全衔级，2026-09-04）；被动再生 10/9/7/6% maxHp/s 按衔级（2026-09-16 用户大幅提升：原 1/2/3/4%）；技能不再治疗自身（boss 亦然）；治疗范围 180 与预警圈同源、Boss 群体回血 240' }),
  explode: spec('explode', ['蓄力 0.8s 内拉开爆距或沉默', '引爆尸位远离同伴'], 0, 1, { notes: '爆无 120px 上限（2026-09-04）；2026-09-16 用户定稿：亡语 = 即死——自爆命中任意剩余生命条直接 1 命坠机/救援/判负（不再逐条扣减，双人协作仍走待救援复活窗口）；Boss 衔级主动技能已拆除（机能破坏）；沉默期蓄力暂停不引爆' }),
  shield: spec('shield', ['护盾窗口转火其他目标', '盾 = 纯免疫窗口（无弱点缺口）'], 0, 1, { notes: '2026-09-04 定稿：duration 2.5s→2026-09-16 3.0s、cd 6.5/6/5.5/5；光环移除（SHIELD_AURA 作废）；2026-09-16 用户定稿：Boss/小Boss 弱点扇区机制整体移除——盾开期间全额格挡所有伤害来源（盾窗 ≈3.8s），反制 = 转火/等盾结束' }),
  fan: spec('fan', ['锁角瞬移/横脱弧线', '精英二段需二次变向', '代际衰减作废（所有分裂代均可扫）'], 1, 1, { notes: '同屏横扫 ≤1（错峰）；2026-09-04 用户定稿：FAN_SWEEP_INHERIT_GEN=∞ 代际衰减作废，子代每归可扫；Boss 技能=弧线横扫' }),
  tadpole: spec('tadpole', ['压繁殖硬上限逼 deferred', '优先点杀母体'], 0, 1, { notes: '繁殖节拍按衔级：普通 2s×1、精英 7s×3、miniboss 8s×4、boss 9s×5（2026-09-16 用户定稿：精英+2/小Boss+3/Boss+4 秒；TADPOLE_RANK_CHILDREN）；子代血 20%、子体体型 = 母体半径 ×0.5（TADPOLE_CHILD_SIZE_RATIO，2026-09-16 新增）' }),
  magnet: spec('magnet', ['与 frost aura 同帧禁令轮换', '保持范围外'], 0, 0.1, { undodgeable: true, notes: '2026-09-16 全面强化：被动牵引力 70/95/110/130 px/s、范围 250/280/330/390；精英+ 群体吸附——范围内每个病毒个体同样被拽向本体（吸力系数 0.8）；主动磁吸脉冲 cd 5s 预警 0.5s 强拉 100px；bossResist=MECHANIC_RESIST.boss.pull（2026-09-24 强化：0.2→0.1）' }),
  vampire: spec('vampire', ['收割被抽干的 1 血供体', '0.5s 节拍面保证供体 1 血不死', '优先点杀断供'], 0, 1, { notes: '2026-09-04 定稿：每 0.5s 一 beat 抽供体（170px）自身 maxHp 的 5%；供体最小 1 血不死；2026-09-16 用户定稿：吸血无任何血量上限——节拍与 Boss 连线均不再按 maxHp 封顶（v.hp 可越过 maxHp 堆血，旧 Boss 12% 闸 VAMPIRE_BOSS_DRAIN_CAP 退役；Boss 秒级限伤令牌桶仍全额生效）。2026-09-15 批 C：节拍全周期 = telegraph 0.1 + duration 0.1 + recovery 0.05 + cd 0.25 = 0.5s 整' }),
  devourer: spec('devourer', ['清小怪断粮（转化传染会滚雪球）', '保持范围外（自身半径+100px）'], 0, 1, { notes: '用户定稿：转化传染（目标变 devourer 不消失，同 rank/体型/分裂等级）；只能吞噬「次一级」单位——boss 只能吞 miniboss、miniboss 只能吞 elite、elite 只能吞 normal（childRank 映射），普通个体（最低衔级）只能吞其他普通个体且自身分裂级数必须严格高于目标（"只有分裂等级高于对方才会转化"）；精英+ 主动每 2s 体型 ×1.05 真实半径成长，达到下一衔体型下限基准即进化（含 splitLevel）；boss ×1.75 封顶不进化' }),
  summoner: spec('summoner', ['压召唤硬上限逼 deferred', '清掉场上后代释放额度'], 0, 1, { notes: '随机新类型复制体（同体型/衔级/分裂深度，召唤者自身不进入池）；子血 = 自身 50%；2026-09-16 用户定稿：取消「至多 2 次」生命周期限制——每个召唤者个体独立同屏上限 SUMMONER_ALIVE_CAP_BY_RANK（boss/miniboss ≤2、elite ≤3、normal ≤5，按 summonerId 精确归属计数），后代死亡释放额度、cd 10s 走完可再召；2026-09-16 二次定稿：首召 cd 固定 2s（SUMMONER_FIRST_CD，releases===0 判定）之后每次固定 10s——旧「首召 2s + 沉默哨强制节拍」组合不恢复，RANK_CD.summoner 通道保持删除' }),
  ghost: spec('ghost', ['目标环预警离开落点', '相位只在 active，预警/恢复期可输出'], 0, 1, { notes: 'cd 5s（2026-09-04 7→5）；传送落点不与冲锋终点重叠' }),
  frost: spec('frost', ['等预警后再进 250/400/全场 aura（不可闪避）', '冻住期间无输出'], 0, 0.3, { undodgeable: true, notes: '命中冻结 FROST_FREEZE_MS（不可移动，优先于减速）；精英+ aura 30% 减速（250/400/全场，与 magnet 同帧轮换）；bossResist=MECHANIC_RESIST.boss.slow（2026-09-24 强化：0.5→0.3）' }),
  spore: spec('spore', ['预警圈内走位避开主动云', '绕开孢云弹道（主动云与死亡云并存）'], 0, 1, { notes: '2026-09-16 用户重定稿：由死亡触发升级为主动技能——telegraph 0.6s 预警圈 → 主动放出一朵与本体同半径的云（r = v.r、中心 = 本体中心），cd 8/7/6/5s 按衔级（RANK_CD_BY_RANK.spore）；死亡孢云（本体 ×2/×2.6 范围）保留在 killVirus 结算，主动云与死亡云并存；Boss/小Boss 遭遇战同口径（本体放云，原「玩家高度双云」旧风格撤销）' }),
  charger: spec('charger', ['无瞄准随机方向（读帧预警）', '读冲刺方向横脱'], 0, 1, { notes: '2026-09-16 用户定稿：同屏冲锋数量 ≤2 的门整体移除（世界级并发闸退役，不再有同时冲锋上限）；全部随机方向无瞄准；cd 普通 5s / 精英 5 / 小Boss 8 / Boss 8，冲刺：普通/精英 3s、小Boss/Boss 5s（CHARGER_BOSS_DASH_MS）；冲刺速度 = 快速病毒 ×2 = 264 px/s 绝对速度（132×2 全衔统一，不走 skillSpeed 缩放）' }),
  reflector: spec('reflector', ['等偏转扇区转外再输出', '非投射来源不受偏转'], 0, 1, { notes: 'elite+ 再加 30/40/50% 伤害吸收（每次独立掷骰）；Boss 主动弹幕已拆除（2026-09-04）' }),
  berserk: spec('berserk', ['50% 血立即狂暴（0 蓄力硬直）', '狂暴 224px/s（=快速×1.7）不贪刀', 'elite+ 主动 4s cd ×1.5s 提速 170/185/200'], 0, 1, { telegraphMs: BERSERK_RAGE_TELEGRAPH_MS, notes: '2026-09-16 用户定稿：取消蓄力硬直（telegraph 0ms，跌破 50% 血立即进入狂暴——快速病毒 ×1.7 = 224px/s 固定速度）；精英+ 主动提速档 170/185/200 保留' }),
}

// §1.1 第 13 条：不可闪避机制清单（同帧至多放行一种，world.updateViruses 按帧奇偶轮换）。
export const UNDODGEABLE_MECHANICS: VirusType[] =
  (Object.keys(MECHANIC_BALANCE_SPECS) as VirusType[]).filter(t => MECHANIC_BALANCE_SPECS[t].undodgeable === true)
