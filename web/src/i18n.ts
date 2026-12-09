export type Locale = 'zh-CN' | 'en'

export const LOCALE_STORAGE_KEY = 'starsweep.locale.v1'

const CHINESE_TO_ENGLISH: Readonly<Record<string, string>> = {
  '病毒猎手': 'Virus Hunter',
  '病毒猎手 · STARSWEEP': 'Virus Hunter · STARSWEEP',
  '等待出击': 'Awaiting launch',
  '平衡实验室': 'Balance Lab',
  '游戏模块': 'Game sections',
  '开始玩': 'Play',
  '机库升级': 'Hangar upgrades',
  '更多工具': 'More tools',
  '更多游戏工具': 'More game tools',
  '出击作战': 'Sortie',
  '机库整备': 'Hangar',
  '病毒图鉴': 'Encyclopedia',
  '回放剧场': 'Replay Theatre',
  '开始出击': 'Launch',
  '暂停': 'Pause',
  '操作指南': 'Controls',
  '音量': 'Audio',
  '总音量': 'Master',
  '音乐': 'Music',
  '音效': 'Effects',
  '静音': 'Mute',
  '剩余': 'Left',
  '金币': 'Credits',
  '主 / 副武器': 'Main / support weapons',
  '连击': 'Combo',
  '进阶小队设置': 'Advanced squad settings',
  '进阶：小队与战术': 'Advanced: squad and tactics',
  '快速选择上手编队': 'Choose a starter squad',
  '单舰上手（新手推荐）': 'Solo (recommended)',
  '4 艘编队（爽快弹幕）': '4-ship squad',
  '立即开玩': 'Play now',
  '图文新手引导': 'Beginner guide',
  '小队规模': 'Squad size',
  '战术人格': 'Pilot personality',
  '协战武器': 'Co-op weapon',
  '无协战武器': 'No co-op weapon',
  '主武器超频进化': 'Primary overclock evolution',
  '协战武器超频进化': 'Co-op overclock evolution',
  '突击先锋': 'Vanguard',
  '重装炮艇': 'Gunship',
  '幽灵狙手': 'Ghost sniper',
  '游击侧翼': 'Flanker',
  '圣盾护卫': 'Guardian',
  '战术大脑': 'Tactician',
  '能量炮': 'Energy Cannon',
  '日冕火焰': 'Corona Flamethrower',
  '轨道激光': 'Orbital Laser',
  '追踪导弹': 'Homing Missile',
  '环轨无人机': 'Orbiting Drones',
  '先锋狙击机': 'Vanguard Sniper',
  '双联增幅线': 'Twin Boost Line',
  '电锯切割器': 'Orbiting Saw',
  '酸液喷射器': 'Corrosive Mortar',
  '时间缓滞场': 'Time Dilation Dome',
  '地狱塔': 'Inferno Tower',
  '晶泡机': 'Crystal Bubble Trap',
  '蜂群导弹': 'Sky Hive Swarm',
  '黑洞发生器': 'Black Hole Generator',
  '圣光庇护': 'Seraphic Ward',
  '连锁闪电': 'Chain Lightning',
  '激光利刃': 'Laser Blade',
  '核弹发射器': 'Nuclear Launcher',
  'W01 · 弹射炮': 'W01 · Energy Cannon',
  'W02 · 日冕火焰': 'W02 · Corona Flamethrower',
  'W03 · 轨道激光': 'W03 · Orbital Laser',
  'W04 · 追踪导弹': 'W04 · Homing Missile',
  'W05 · 环轨无人机': 'W05 · Orbiting Drones',
  'W06 · 先锋突击': 'W06 · Vanguard Sniper',
  'W07 · 双线推进': 'W07 · Twin Boost Line',
  'W08 · 锯刃环轨': 'W08 · Orbiting Saw',
  'W09 · 酸蚀池': 'W09 · Corrosive Mortar',
  'W10 · 时间力场': 'W10 · Time Dilation Dome',
  'W11 · 地狱火塔': 'W11 · Inferno Tower',
  'W12 · 泡沫陷阱': 'W12 · Crystal Bubble Trap',
  'W13 · 蜂群导弹': 'W13 · Sky Hive Swarm',
  'W14 · 黑洞': 'W14 · Black Hole Generator',
  'W15 · 圣光护卫': 'W15 · Seraphic Ward',
  'W16 · 连锁闪电': 'W16 · Chain Lightning',
  'W17 · 刀锋弧斩': 'W17 · Laser Blade',
  'W18 · 核子打击': 'W18 · Nuclear Launcher',
  'APEX-01 · 疾风迅影': 'APEX-01 · Swiftwind',
  'TITAN-02 · 震荡巨像': 'TITAN-02 · Quake Colossus',
  'CHRONO-03 · 泥沼时钟': 'CHRONO-03 · Chrono Mire',
  'BROOD-04 · 霓虹母巢': 'BROOD-04 · Neon Broodmother',
  'CYCLONE-05 · 飓风双镰': 'CYCLONE-05 · Cyclone Twinblades',
  'MIASMA-06 · 瘴气菌皇': 'MIASMA-06 · Miasma Mycarch',
  'CRIMSON-07 · 猩红血皇': 'CRIMSON-07 · Crimson Bloodlord',
  'FURY-08 · 熔核狂狮': 'FURY-08 · Fury Lion',
  'NOVA-09 · 殉爆恒星': 'NOVA-09 · Nova Star',
  'LANCE-10 · 折跃枪骑': 'LANCE-10 · Warp Lancer',
  'PULSAR-11 · 磁暴脉冲星': 'PULSAR-11 · Magnetar Pulsar',
  'PRISM-12 · 棱镜光尊': 'PRISM-12 · Prism Sovereign',
  'GLACIER-13 · 极寒霜后': 'GLACIER-13 · Glacier Queen',
  'HUNTER-14 · 天眼猎杀者': 'HUNTER-14 · All-Seeing Hunter',
  'AEGIS-15 · 圣盾堡垒': 'AEGIS-15 · Aegis Citadel',
  'WRAITH-16 · 量子魅影': 'WRAITH-16 · Quantum Wraith',
  'MAW-17 · 虚空巨噬': 'MAW-17 · Void Maw',
  'SERAPH-18 · 纳米圣愈': 'SERAPH-18 · Nano Seraph',
  'HYDRA-19 · 裂变九头蛇': 'HYDRA-19 · Fission Hydra',
  'NEXUS-20 · 折跃枢纽': 'NEXUS-20 · Warp Nexus',
  '电弧弹球场': 'Arc Ball Lightning Field',
  '永动棱镜阵': 'Eternal Prism Array',
  '焦熔剧毒爆': 'Volatile Melt',
  '光刃十字裁决': 'Cross-Blade Verdict',
  '饱和打击指挥链': 'Saturation Strike Command',
  '猎杀蜂群网络': 'Hunter Mark Network',
  '神圣锯刃壁垒': 'Holy Saw Bastion',
  '引力奇点监狱': 'Gravitational Prison',
  '熔甲穿透射线': 'Melt Armor Ray',
  '雷爆晶泡链': 'Thunder Crystal Chain',
  '轨道弹球加速器': 'Orbital Marble Slingshot',
  '时停核冬降临': 'Nuclear Winter',
  '铁三角 · 3 艘': 'Iron Triangle · 3 ships',
  '弹球狂潮 · 6 艘': 'Ricochet Barrage · 6 ships',
  '元素接力 · 4 艘': 'Elemental Relay · 4 ships',
  '星穹舰队 · 10 艘': 'Star Fleet · 10 ships',
  '自定义编队 · 逐舰配置后应用本次出击。': 'Custom squad · Configure each ship before applying the sortie.',
  '副武器槽位': 'Support weapon slot',
  '初始遗物槽位': 'Starting relic slot',
  '擦弹范围': 'Graze radius',
  '暴走充能效率': 'Overdrive charge rate',
  'AI 协同': 'AI coordination',
  '救援效率': 'Rescue efficiency',
  '战斗收益': 'Combat income',
  '悬赏收益': 'Bounty income',
  '连击收益': 'Combo rewards',
  '勋章收益': 'Medal rewards',
  '僚机火力效率': 'Wingman power',
  '僚机射速效率': 'Wingman rate',
  '主炮火力效率': 'Primary power',
  '主炮射速效率': 'Primary rate',
  '遗物容量': 'Relic capacity',
  '每日奖励': 'Daily reward',
  '小队槽位 03': 'Squad slot 03',
  '小队槽位 04': 'Squad slot 04',
  '小队槽位 05': 'Squad slot 05',
  '小队槽位 06': 'Squad slot 06',
  '小队槽位 07': 'Squad slot 07',
  '小队槽位 08': 'Squad slot 08',
  '小队槽位 09': 'Squad slot 09',
  '小队槽位 10': 'Squad slot 10',
  '解除静音': 'Unmute',
  '浏览器存储不可用，本次配置仅保存在当前页面。': 'Browser storage is unavailable. This config is saved for this page only.',
  '配置已保存。应用后将在下次出击生效。': 'Config saved. Apply it for the next sortie.',
  '配置保存失败。': 'Config save failed.',
  '出击配置已发送至仿真引擎。': 'Sortie config sent to the simulation engine.',
  '仿真引擎已接受本次出击配置。': 'Simulation engine accepted the sortie config.',
  '仿真引擎拒绝了本次出击配置。': 'Simulation engine rejected the sortie config.',
  '此筛选条件下暂无成就。': 'No achievements match these filters.',
  '无法载入成就档案。': 'Unable to load the career archive.',
  '升级失败，请稍后重试。': 'Upgrade failed. Try again later.',
  '前置科技未满足或信用点不足，无法解锁。': 'Requirements are unmet or credits are insufficient.',
  '永久武器升级': 'Permanent weapon upgrades',
  '飞行员科技解锁': 'Pilot technology unlocks',
  '成就分类': 'Achievement category',
  '当前存档槽': 'Current save slot',
  '载入小队预设': 'Load squad preset',
  '启用本地双人协作': 'Enable local co-op',
  '飞行员主武器': 'Pilot primary weapon',
  '飞行员副武器': 'Pilot support weapon',
  '飞行员融合武器': 'Pilot fusion weapon',
  '飞行员武器进化': 'Pilot weapon evolution',
  '已保存录像': 'Saved replays',
  '病毒图鉴与平衡实验室': 'Encyclopedia and Balance Lab',
  'Boss 战遭遇': 'Boss encounter',
  '仿真小队人数': 'Simulation squad size',
  '仿真样本数': 'Simulation sample count',
  '仿真病毒编队': 'Simulation virus roster',
  '自定义波次病毒编队': 'Custom-wave virus roster',
  '生成后，复制并发送给队友': 'After generating, copy and send to your teammate',
  '粘贴队友返回的应答代码': 'Paste the answer code from your teammate',
  '粘贴房主发送的邀请代码': 'Paste the offer code from the host',
  '生成后，复制并返回房主': 'After generating, copy and return it to the host',
  '粘贴 Base64 录像码': 'Paste a Base64 replay code',
  '选择一场战局以查看分享码': 'Select a run to view its share code',
  '1 艘 · 单舰': '1 ship · Solo',
  '2 艘': '2 ships',
  '3 艘': '3 ships',
  '4 艘': '4 ships',
  '5 艘': '5 ships',
  '6 艘': '6 ships',
  '7 艘': '7 ships',
  '8 艘': '8 ships',
  '9 艘': '9 ships',
  '10 艘': '10 ships',
  '战术指令': 'Tactical orders',
  '集火': 'Focus fire',
  '散开': 'Spread',
  '护航': 'Escort',
  '自由猎杀': 'Free hunt',
  '全力进攻': 'All-out attack',
  '4 艘战机 · 3 架僚机 · 自由猎杀': '4 ships · 3 wingmen · Free hunt',
  '作战区域': 'Combat arena',
  '画质': 'Quality',
  '高': 'High',
  '中': 'Medium',
  '低': 'Low',
  '护盾': 'Shield',
  '波次': 'Wave',
  '分数': 'Score',
  '编队': 'Squad',
  '核心状态': 'Core status',
  '失衡': 'Stagger',
  '暴走充能': 'Overdrive',
  '移动 · 指针 / WASD / 手柄': 'Move · Pointer / WASD / Gamepad',
  '长按 · 暴走': 'Hold · Overdrive',
  '暴走 · SPACE / 手柄': 'Overdrive · SPACE / Gamepad',
  '飞行速览': 'Flight briefing',
  '第 1 步 / 共 4 步': 'Step 1 / 4',
  '驾驶战机': 'Pilot your ship',
  '将指针移入战场、滑动手指，或使用 WASD / 方向键移动。也可通过手柄左摇杆操控。': 'Move the pointer into the arena, swipe, or use WASD / arrow keys. A gamepad left stick also works.',
  '上一步': 'Back',
  '跳过': 'Skip',
  '下一步': 'Next',
  '战术强化 · BREATHER': 'Tactical upgrade · BREATHER',
  '三选一': 'Choose one of three',
  '选择强化': 'Choose an upgrade',
  '选择一项改写本局战术的强化，按 1 / 2 / 3 快速选择。': 'Choose an upgrade for this sortie, or press 1 / 2 / 3.',
  '出击配置': 'Sortie config',
  '作战模式': 'Mode',
  '战役': 'Campaign',
  '无尽': 'Endless',
  'Boss 车轮战': 'Boss rush',
  '每日挑战': 'Daily challenge',
  '战役关卡': 'Campaign level',
  '随机种子': 'Seed',
  '小队预设': 'Squad preset',
  '本地双人协作': 'Local co-op',
  '启用第二名玩家': 'Enable player 2',
  '驾驶与联机模式': 'Pilot and co-op modes',
  'AI 指挥官观战': 'AI commander',
  '舰队观战': 'Fleet spectator',
  '速度': 'Speed',
  'AI 指挥官观战速度': 'AI commander spectator speed',
  '舰队实时每机 DPS': 'Live per-ship fleet DPS',
  '每机 DPS': 'Per-ship DPS',
  '近 5 秒': 'Last 5 s',
  '等待战斗数据': 'Waiting for combat data',
  '舰位 01': 'Ship 01',
  '舰位 02': 'Ship 02',
  '舰位 03': 'Ship 03',
  '舰位 04': 'Ship 04',
  '舰位 05': 'Ship 05',
  '舰位 06': 'Ship 06',
  '舰位 07': 'Ship 07',
  '舰位 08': 'Ship 08',
  '舰位 09': 'Ship 09',
  '舰位 10': 'Ship 10',
  'WebRTC P2P 直连协作': 'WebRTC P2P co-op',
  'AI 操控主舰，你负责下达战术指令。': 'AI pilots the lead ship while you issue tactical orders.',
  '启用第二驾驶位，与队友交换 WebRTC 信令码。': 'Enable pilot two and exchange WebRTC signaling codes with a teammate.',
  '配置 P2P 信令 · 手动交换连接码': 'Configure P2P signaling · Exchange codes manually',
  '一方创建邀请并发送给队友；队友生成应答后发回。ICE 收集完成后再复制代码。': 'Create an offer and send it to your teammate. They return an answer after ICE gathering completes.',
  '本机角色': 'Local role',
  '房主 · 创建邀请': 'Host · Create offer',
  '队友 · 加入邀请': 'Guest · Join offer',
  '连接状态': 'Connection',
  '未连接': 'Disconnected',
  '1 · 创建邀请': '1 · Create offer',
  '生成邀请代码': 'Generate offer code',
  '2 · 发送给队友': '2 · Send to teammate',
  '复制邀请代码': 'Copy offer code',
  '3 · 粘贴队友应答': '3 · Paste teammate answer',
  '连接队友': 'Connect teammate',
  '1 · 粘贴房主邀请': '1 · Paste host offer',
  '生成应答代码': 'Generate answer code',
  '2 · 发回给房主': '2 · Send back to host',
  '复制应答代码': 'Copy answer code',
  '勾选 P2P 联机后开始信令。': 'Enable P2P co-op to begin signaling.',
  '关闭连接': 'Close connection',
  '主武器': 'Primary weapon',
  '副武器': 'Support weapon',
  '跨武器融合': 'Weapon fusion',
  '无融合': 'No fusion',
  '自定义小队 · 配置各舰后应用出击。': 'Custom squad · Configure ships, then apply the sortie.',
  '战役航线 · 选择起始星区': 'Campaign route · Choose a starting sector',
  '近地蓝星': 'Orbital Bastion',
  '琥珀星云': 'Amber Nebula',
  '极寒晶界': 'Cryo Expanse',
  '腐化瘴域': 'Miasma Rift',
  '熔核星缘': 'Solar Crucible',
  '虚空回廊': 'Void Corridor',
  '飞行员档案': 'Pilot profile',
  '成长与升级': 'Progression',
  '存档槽': 'Save slot',
  '槽位 1': 'Slot 1',
  '槽位 2': 'Slot 2',
  '槽位 3': 'Slot 3',
  '第 1 关': 'Level 1',
  '信用点': 'Credits',
  '声望': 'Prestige',
  '星核': 'Star cores',
  '主炮威力': 'Primary power',
  '等级 1': 'Level 1',
  '等级 8': 'Level 8',
  '— 信用点': '— credits',
  '主炮射速': 'Primary rate',
  '副武器威力': 'Support power',
  '副武器射速': 'Support rate',
  '舰载科技': 'Ship technology',
  '升级将在下次出击生效': 'Upgrades apply next sortie',
  '导出档案': 'Export profile',
  '导入档案': 'Import profile',
  '生涯成就': 'Career achievements',
  '等待引擎载入': 'Waiting for engine',
  '分类': 'Category',
  '全部': 'All',
  '状态': 'Status',
  '已解锁': 'Unlocked',
  '未解锁': 'Locked',
  '声望升阶': 'Ascend',
  '应用出击配置以载入存档。': 'Apply the sortie config to load a save.',
  '主武器进化': 'Primary evolution',
  '副武器进化': 'Support evolution',
  '小队配置': 'Squad config',
  '逐舰设置人格与武器': 'Set each ship’s role and weapons',
  '应用出击配置': 'Apply sortie config',
  '配置已保存在本地，等待引擎载入。': 'Config saved locally · Waiting for engine',
  '确定性战局档案': 'Deterministic combat archive',
  '重播、分享录像，并从选定帧接管战斗。': 'Replay and share runs, then take over from any selected frame.',
  '最近战局': 'Recent runs',
  '导入分享码': 'Import share code',
  '导入录像': 'Import replay',
  '导出所选': 'Export selected',
  '分享码': 'Share code',
  '当前录像': 'Current replay',
  '尚未选择录像': 'No replay selected',
  '播放位置': 'Position',
  '播放速度': 'Playback speed',
  '播放录像': 'Play replay',
  '从此帧接管': 'Take over from frame',
  '暂无录像。': 'No replays yet.',
  '21 种病毒 · 实战物种目录': '21 viruses · Combat catalog',
  '● 已连接 Rust 核心': '● Rust core connected',
  '在同一套 Rust 仿真中预览病毒形态、Boss 阶段与武器构筑，随后直接接管试打。': 'Preview virus forms, Boss phases, and weapon builds in the Rust simulation, then take over the fight.',
  '病毒种类': 'Virus type',
  '形态': 'Rank',
  '普通': 'Normal',
  '精英': 'Elite',
  '小 Boss': 'Mini-Boss',
  'Boss': 'Boss',
  'Boss 剧本': 'Boss encounter',
  '入场阶段': 'Entry phase',
  '阶段 I': 'Phase I',
  '阶段 II': 'Phase II',
  '阶段 III': 'Phase III',
  '融合技': 'Fusion',
  '图鉴试炼主武器': 'Encyclopedia primary weapon',
  '图鉴试炼副武器': 'Encyclopedia support weapon',
  '基础集群单位': 'Basic swarm unit',
  '放招预览': 'Preview attack',
  '亲自接管试打': 'Take over trial',
  'AI 继续演示': 'Resume AI demo',
  '结束试炼': 'End trial',
  '加入当前战场': 'Add to current battle',
  '选择形态、Boss 阶段与武器后开始预览。': 'Choose a form, Boss phase, and weapons to preview.',
  '确定性战役分析': 'Deterministic campaign analysis',
  '● WASM 仿真工作线程': '● WASM simulation worker',
  '编排波次或选择 Boss，通过 Rust 引擎与小队规划器运行确定性仿真。': 'Build a wave or choose a Boss, then run a deterministic simulation with the Rust engine and squad planner.',
  '仿真场景': 'Scenario',
  '自定义病毒波次': 'Custom virus wave',
  'Boss 战': 'Boss battle',
  'Boss 车轮难度': 'Boss rush tier',
  '无尽层级': 'Endless tier',
  '选择编队预设': 'Choose a squad preset',
  '关卡': 'Level',
  '小队': 'Squad',
  '仿真副武器': 'Simulation support weapon',
  '样本数': 'Samples',
  '50 局': '50 runs',
  '200 局': '200 runs',
  '500 局': '500 runs',
  '难度层级': 'Difficulty tier',
  '敌人数量': 'Enemy count',
  '病毒编队': 'Virus roster',
  '迅捷': 'Swift',
  '中型': 'Medium',
  '重装': 'Armored',
  '蝌蚪': 'Tadpole',
  '扇形': 'Fan',
  '孢子': 'Spore',
  '吸血': 'Vampire',
  '狂暴': 'Berserker',
  '爆裂': 'Exploder',
  '冲锋': 'Charger',
  '磁暴': 'Magnetar',
  '反射': 'Reflector',
  '寒霜': 'Frost',
  '追踪': 'Tracker',
  '幽灵': 'Ghost',
  '吞噬': 'Devourer',
  '治疗': 'Healer',
  '分裂': 'Splitter',
  '召唤': 'Summoner',
  '开始仿真': 'Run simulation',
  '导出配置': 'Export config',
  '导入配置': 'Import config',
  '就绪 · 已选 50 局': 'Ready · 50 runs selected',
  '引擎运行中 · 60 Hz': 'Engine online · 60 Hz',
  '回放结束。': 'Replay ended.',
  '回放已暂停。': 'Replay paused.',
  '回放继续播放。': 'Replay resumed.',
  '回放位置已更新。': 'Replay position updated.',
  '已从所选回放帧接管战斗。': 'Sortie taken over from the selected replay frame.',
}

const ENGLISH_TO_CHINESE = new Map(
  Object.entries(CHINESE_TO_ENGLISH).map(([chinese, english]) => [english, chinese]),
)

export function localeFromPreference(value: string | null): Locale {
  return value === 'en' ? 'en' : 'zh-CN'
}

export function translateText(value: string, locale: Locale): string {
  const translated = locale === 'zh-CN'
    ? ENGLISH_TO_CHINESE.get(value)
    : CHINESE_TO_ENGLISH[value]
  if (translated !== undefined) return translated
  return translateDynamicText(value, locale)
}

function translateDynamicText(value: string, locale: Locale): string {
  const patterns: Array<[RegExp, (match: RegExpExecArray) => string]> = locale === 'en'
    ? [
        [/^战机 (\d{2})$/, match => `Ship ${match[1]}`],
        [/^科技 (\d{2})$/, match => `Tech ${match[1]}`],
        [/^第 (\d+) 关$/, match => `Campaign ${match[1]}`],
        [/^等级 (\d+)$/, match => `Level ${match[1]}`],
        [/^(.+) 信用点$/, match => `${match[1]} credits`],
        [/^帧 (\d+) · 编队 (\d+) 艘 · HASH ([\da-f]+)$/i, match => `Tick ${match[1]} · Squad ${match[2]} ships · HASH ${match[3]}`],
        [/^(\d+) 艘战机 · (\d+) 名人类 · (\d+) 架 AI 僚机 · (.+)$/, match => `${match[1]} ships · ${match[2]} human · ${match[3]} AI wingmen · ${translateText(match[4], 'en')}`],
        [/^(\d+) 艘战机 · (\d+) 架僚机 · (.+)$/, match => `${match[1]} ships · ${match[2]} wingmen · ${translateText(match[3], 'en')}`],
        [/^阶段 (I{1,3}) · (\d+%)$/, match => `Phase ${match[1]} · ${match[2]}`],
      ]
    : [
        [/^Ship (\d{2})$/, match => `战机 ${match[1]}`],
        [/^Tech (\d{2})$/, match => `科技 ${match[1]}`],
        [/^Campaign (\d+)$/, match => `第 ${match[1]} 关`],
        [/^Level (\d+)$/, match => `等级 ${match[1]}`],
        [/^(.+) credits$/, match => `${match[1]} 信用点`],
        [/^Tick (\d+) · Squad (\d+) ships · HASH ([\da-f]+)$/i, match => `帧 ${match[1]} · 编队 ${match[2]} 艘 · HASH ${match[3]}`],
        [/^(\d+) ships · (\d+) human · (\d+) AI wingmen · (.+)$/, match => `${match[1]} 艘战机 · ${match[2]} 名人类 · ${match[3]} 架 AI 僚机 · ${translateText(match[4], 'zh-CN')}`],
        [/^(\d+) ships · (\d+) wingmen · (.+)$/, match => `${match[1]} 艘战机 · ${match[2]} 架僚机 · ${translateText(match[3], 'zh-CN')}`],
        [/^Phase (I{1,3}) · (\d+%)$/, match => `阶段 ${match[1]} · ${match[2]}`],
      ]

  for (const [pattern, format] of patterns) {
    const match = pattern.exec(value)
    if (match) return format(match)
  }
  return value
}

function applyLocale(root: Document, locale: Locale, toggle: HTMLButtonElement): void {
  const walker = root.createTreeWalker(root.body, NodeFilter.SHOW_TEXT)
  while (walker.nextNode()) translateTextNode(walker.currentNode, locale)

  root.querySelectorAll<HTMLElement>('*').forEach(element => translateAttributes(element, locale))
  root.documentElement.lang = locale
  root.title = locale === 'en' ? 'Virus Hunter · STARSWEEP' : '病毒猎手 · STARSWEEP'
  root.querySelector<HTMLMetaElement>('meta[name="description"]')?.setAttribute(
    'content',
    locale === 'en'
      ? 'Virus Hunter · STARSWEEP, a Rust and WebAssembly deep-space arcade survival game.'
      : '病毒猎手 · STARSWEEP，一款由 Rust 与 WebAssembly 驱动的深空弹幕生存游戏。',
  )
  toggle.textContent = locale === 'en' ? '中文' : 'EN'
  toggle.setAttribute('aria-label', locale === 'en' ? '切换到简体中文' : 'Switch to English')
  toggle.setAttribute('aria-pressed', String(locale === 'en'))
}

function translateTextNode(node: Node, locale: Locale): void {
  const text = node.nodeValue
  if (text === null || text.trim() === '') return
  const leading = text.match(/^\s*/)?.[0] ?? ''
  const trailing = text.match(/\s*$/)?.[0] ?? ''
  const content = text.slice(leading.length, text.length - trailing.length)
  const parent = node.parentElement
  if (!parent || parent.closest('script, style, textarea, [data-locale-control]')) return
  const translated = translateText(content, locale)
  if (translated !== content) node.nodeValue = `${leading}${translated}${trailing}`
}

function translateAttributes(element: HTMLElement, locale: Locale): void {
  for (const attribute of ['aria-label', 'placeholder', 'title']) {
    const value = element.getAttribute(attribute)
    if (value === null) continue
    const translated = translateText(value, locale)
    if (translated !== value) element.setAttribute(attribute, translated)
  }
}

function mountLanguageToggle(root: Document): void {
  const toggle = root.querySelector<HTMLButtonElement>('#languageToggle')
  if (!toggle) return

  let locale: Locale = 'zh-CN'
  try {
    locale = localeFromPreference(root.defaultView?.localStorage.getItem(LOCALE_STORAGE_KEY) ?? null)
  } catch {
    locale = 'zh-CN'
  }
  applyLocale(root, locale, toggle)

  toggle.addEventListener('click', () => {
    locale = locale === 'zh-CN' ? 'en' : 'zh-CN'
    try {
      root.defaultView?.localStorage.setItem(LOCALE_STORAGE_KEY, locale === 'en' ? 'en' : 'zh-CN')
    } catch {
      // The in-memory language switch remains available when storage is blocked.
    }
    applyLocale(root, locale, toggle)
  })

  const observer = new MutationObserver(records => {
    for (const record of records) {
      if (record.type === 'characterData') {
        translateTextNode(record.target, locale)
        continue
      }
      if (record.type === 'attributes' && record.target instanceof HTMLElement) {
        translateAttributes(record.target, locale)
        continue
      }
      for (const addedNode of record.addedNodes) {
        if (addedNode instanceof HTMLElement) {
          const walker = root.createTreeWalker(addedNode, NodeFilter.SHOW_TEXT)
          while (walker.nextNode()) translateTextNode(walker.currentNode, locale)
          translateAttributes(addedNode, locale)
          addedNode.querySelectorAll<HTMLElement>('*').forEach(element => translateAttributes(element, locale))
        } else if (addedNode.nodeType === Node.TEXT_NODE) {
          translateTextNode(addedNode, locale)
        }
      }
    }
  })
  observer.observe(root.body, {
    attributes: true,
    attributeFilter: ['aria-label', 'placeholder', 'title'],
    characterData: true,
    childList: true,
    subtree: true,
  })
}

if (typeof document !== 'undefined') mountLanguageToggle(document)
