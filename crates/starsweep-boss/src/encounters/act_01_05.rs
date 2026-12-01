use crate::script::*;
use starsweep_combat::Element;
use starsweep_content::{BossId, FormationId};

#[allow(clippy::too_many_arguments)]
const fn pattern(
    kind: PatternKind,
    telegraph_ticks: u16,
    active_ticks: u16,
    cooldown_ticks: u16,
    projectile_count: u8,
    speed: f32,
    damage: f32,
    radius: f32,
    safe_lane_center_permille: u16,
    safe_lane_width_permille: u16,
) -> PatternSpec {
    PatternSpec::new(
        kind,
        telegraph_ticks,
        active_ticks,
        cooldown_ticks,
        projectile_count,
        speed,
        damage,
        radius,
        safe_lane_center_permille,
        safe_lane_width_permille,
    )
}

const fn phase(
    primary: PatternSpec,
    secondary: Option<PatternSpec>,
    ability: BossAbility,
    damage_permille: u16,
    speed_permille: u16,
) -> BossPhaseScript {
    BossPhaseScript::new(primary, secondary, ability, damage_permille, speed_permille)
}

const fn part(
    id: u8,
    hit_points: f32,
    weakness: Option<Element>,
    effect: PartEffect,
) -> BreakablePartSpec {
    BreakablePartSpec::new(id, hit_points, weakness, effect)
}

const INACTIVE_PART_SLOT: BreakablePartSpec =
    part(u8::MAX, 1.0, None, PartEffect::DisablePattern { index: 0 });

pub const SCRIPTS: [BossEncounterScript; 5] = [
    BossEncounterScript {
        boss: BossId::Apex01,
        phase_one: phase(
            pattern(
                PatternKind::AimedFan,
                48,
                18,
                72,
                3,
                270.0,
                5.0,
                11.0,
                500,
                160,
            ),
            Some(pattern(
                PatternKind::DelayedBurst,
                60,
                24,
                90,
                6,
                220.0,
                4.0,
                13.0,
                320,
                180,
            )),
            BossAbility::Dash {
                count: 3,
                speed: 520.0,
            },
            1_000,
            1_000,
        ),
        phase_two: phase(
            pattern(
                PatternKind::CrossGrid,
                42,
                30,
                84,
                8,
                310.0,
                7.0,
                15.0,
                680,
                150,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                54,
                28,
                90,
                5,
                290.0,
                7.5,
                14.0,
                360,
                190,
            )),
            BossAbility::Dash {
                count: 2,
                speed: 640.0,
            },
            1_300,
            1_250,
        ),
        phase_three: phase(
            pattern(
                PatternKind::RingScatter,
                30,
                24,
                60,
                16,
                360.0,
                9.0,
                19.0,
                500,
                210,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                36,
                42,
                72,
                10,
                340.0,
                8.5,
                17.0,
                690,
                170,
            )),
            BossAbility::Dash {
                count: 2,
                speed: 820.0,
            },
            1_650,
            1_500,
        ),
        parts: [
            part(
                0,
                180.0,
                Some(Element::Volt),
                PartEffect::ReduceSpeed { permille: 700 },
            ),
            part(
                1,
                180.0,
                Some(Element::Volt),
                PartEffect::ReduceSpeed { permille: 700 },
            ),
            INACTIVE_PART_SLOT,
            INACTIVE_PART_SLOT,
        ],
        part_count: 2,
        intro_formation: FormationId::BossSoloGuardDiamond,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Titan02,
        phase_one: phase(
            pattern(
                PatternKind::RingScatter,
                54,
                30,
                96,
                10,
                170.0,
                5.5,
                22.0,
                320,
                220,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                48,
                25,
                90,
                2,
                150.0,
                6.0,
                18.0,
                680,
                180,
            )),
            BossAbility::None,
            900,
            800,
        ),
        phase_two: phase(
            pattern(
                PatternKind::GravityArc,
                42,
                36,
                84,
                8,
                230.0,
                8.0,
                28.0,
                650,
                170,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                60,
                30,
                90,
                4,
                180.0,
                7.0,
                20.0,
                360,
                200,
            )),
            BossAbility::Summon {
                count: 4,
                rank: BossSummonRank::Normal,
            },
            1_250,
            1_100,
        ),
        phase_three: phase(
            pattern(
                PatternKind::WaveCurtain,
                36,
                48,
                72,
                18,
                260.0,
                10.0,
                24.0,
                500,
                220,
            ),
            Some(pattern(
                PatternKind::DelayedMinefield,
                60,
                30,
                96,
                6,
                120.0,
                12.0,
                26.0,
                320,
                190,
            )),
            BossAbility::Charge {
                speed: 360.0,
                bounces: 1,
            },
            1_550,
            1_250,
        ),
        parts: [
            part(
                0,
                260.0,
                Some(Element::Corrosive),
                PartEffect::ReduceHazardRadius { permille: 650 },
            ),
            part(
                1,
                260.0,
                Some(Element::Corrosive),
                PartEffect::ReduceHazardRadius { permille: 650 },
            ),
            INACTIVE_PART_SLOT,
            INACTIVE_PART_SLOT,
        ],
        part_count: 2,
        intro_formation: FormationId::BossMeteorCover,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Chrono03,
        phase_one: phase(
            pattern(
                PatternKind::GravityArc,
                60,
                30,
                105,
                5,
                160.0,
                5.0,
                26.0,
                350,
                220,
            ),
            Some(pattern(
                PatternKind::DelayedMinefield,
                54,
                24,
                96,
                8,
                130.0,
                5.5,
                24.0,
                650,
                200,
            )),
            BossAbility::PhaseShift { ticks: 30 },
            950,
            800,
        ),
        phase_two: phase(
            pattern(
                PatternKind::RefractingWall,
                48,
                36,
                90,
                12,
                210.0,
                7.0,
                18.0,
                640,
                180,
            ),
            Some(pattern(
                PatternKind::CrossGrid,
                45,
                30,
                102,
                9,
                225.0,
                7.0,
                15.0,
                340,
                180,
            )),
            BossAbility::PhaseShift { ticks: 42 },
            1_250,
            1_050,
        ),
        phase_three: phase(
            pattern(
                PatternKind::DelayedBurst,
                72,
                18,
                72,
                14,
                300.0,
                8.0,
                15.0,
                500,
                200,
            ),
            Some(pattern(
                PatternKind::BlackHolePull,
                60,
                45,
                120,
                1,
                110.0,
                10.0,
                40.0,
                700,
                220,
            )),
            BossAbility::PhaseShift { ticks: 48 },
            1_500,
            1_200,
        ),
        parts: [
            part(
                0,
                220.0,
                Some(Element::Gravity),
                PartEffect::ReduceHazardRadius { permille: 700 },
            ),
            INACTIVE_PART_SLOT,
            INACTIVE_PART_SLOT,
            INACTIVE_PART_SLOT,
        ],
        part_count: 1,
        intro_formation: FormationId::BossRiftArrival,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Brood04,
        phase_one: phase(
            pattern(
                PatternKind::HomingOrbs,
                54,
                30,
                90,
                4,
                220.0,
                4.0,
                10.0,
                350,
                220,
            ),
            Some(pattern(
                PatternKind::WaveCurtain,
                48,
                40,
                90,
                12,
                160.0,
                5.0,
                13.0,
                650,
                190,
            )),
            BossAbility::Summon {
                count: 4,
                rank: BossSummonRank::Normal,
            },
            1_000,
            900,
        ),
        phase_two: phase(
            pattern(
                PatternKind::DelayedMinefield,
                66,
                30,
                105,
                6,
                150.0,
                7.0,
                15.0,
                650,
                190,
            ),
            Some(pattern(
                PatternKind::AimedFan,
                45,
                22,
                84,
                5,
                270.0,
                7.0,
                12.0,
                350,
                190,
            )),
            BossAbility::Summon {
                count: 3,
                rank: BossSummonRank::Elite,
            },
            1_250,
            1_100,
        ),
        phase_three: phase(
            pattern(
                PatternKind::TwinSpiral,
                36,
                48,
                72,
                16,
                310.0,
                9.0,
                16.0,
                500,
                220,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                42,
                24,
                72,
                5,
                330.0,
                8.0,
                11.0,
                680,
                180,
            )),
            BossAbility::Summon {
                count: 5,
                rank: BossSummonRank::Elite,
            },
            1_600,
            1_350,
        ),
        parts: [
            part(0, 160.0, Some(Element::Thermal), PartEffect::DisableSummons),
            part(1, 160.0, Some(Element::Thermal), PartEffect::DisableSummons),
            INACTIVE_PART_SLOT,
            INACTIVE_PART_SLOT,
        ],
        part_count: 2,
        intro_formation: FormationId::BossTwinMirror,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Cyclone05,
        phase_one: phase(
            pattern(
                PatternKind::SweepLaser,
                60,
                30,
                102,
                2,
                460.0,
                6.0,
                18.0,
                350,
                210,
            ),
            Some(pattern(
                PatternKind::RingScatter,
                45,
                24,
                84,
                14,
                210.0,
                6.0,
                17.0,
                680,
                180,
            )),
            BossAbility::Dash {
                count: 1,
                speed: 420.0,
            },
            1_000,
            950,
        ),
        phase_two: phase(
            pattern(
                PatternKind::RefractingWall,
                48,
                42,
                90,
                12,
                260.0,
                8.0,
                14.0,
                650,
                200,
            ),
            Some(pattern(
                PatternKind::BlackHolePull,
                60,
                30,
                108,
                1,
                90.0,
                9.0,
                44.0,
                350,
                220,
            )),
            BossAbility::Dash {
                count: 2,
                speed: 580.0,
            },
            1_350,
            1_200,
        ),
        phase_three: phase(
            pattern(
                PatternKind::WaveCurtain,
                36,
                48,
                72,
                20,
                320.0,
                10.0,
                18.0,
                690,
                180,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                42,
                36,
                78,
                8,
                340.0,
                10.0,
                16.0,
                330,
                220,
            )),
            BossAbility::Dash {
                count: 3,
                speed: 760.0,
            },
            1_700,
            1_450,
        ),
        parts: [
            part(
                0,
                190.0,
                Some(Element::Cryo),
                PartEffect::DisablePattern { index: 1 },
            ),
            part(
                1,
                190.0,
                Some(Element::Cryo),
                PartEffect::DisablePattern { index: 1 },
            ),
            INACTIVE_PART_SLOT,
            INACTIVE_PART_SLOT,
        ],
        part_count: 2,
        intro_formation: FormationId::BossFinalProcession,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
];

pub const INTRO_HINTS: [&str; 20] = [
    "APEX-01：锁定线出现后持续横移，冲刺结束再切过尾迹散射。",
    "TITAN-02：重锤落点先出现外扩环，观察环隙后再靠近破坏震荡锤。",
    "CHRONO-03：泥沼圈交替膨胀，先选定可穿越的时间带再输出。",
    "BROOD-04：孵化囊张口时会亮起，优先清理幼体或打破囊体。",
    "CYCLONE-05：每次镰刃扫过都有完整弧线预警，沿弧线外侧换位。",
    "MIASMA-06：孢子云会吞噬普通弹，使用热能、酸液、闪电或激光清出走廊。",
    "CRIMSON-07：破坏血晶圣杯核可切断治疗；留意两道追踪血链的预警。",
    "FURY-08：红温冲锋先锁定方向，侧闪后抓住冷却阀开启的弱点窗口。",
    "NOVA-09：爆弹倒计时圈是真实爆炸半径，利用安全角并可推开引信。",
    "LANCE-10：冲锋会沿红线穿刺，撞墙后进入短暂眩晕弱点窗口。",
    "PULSAR-11：引力与斥力脉冲交替，保持可见安全距离再穿过环形磁弹。",
    "PRISM-12：三片棱镜会折射光束，击碎外镜可打开核心弱点窗口。",
    "GLACIER-13：寒流会逐层叠加寒意，热能攻击可破冰；不要在冰棱间停留。",
    "HUNTER-14：红色准星会预测锁定位置，改变航向并拆掉狙击雷达。",
    "AEGIS-15：三面重盾旋转并留出缺口；酸液与电弧能更快击穿护盾。",
    "WRAITH-16：紫色裂隙标记传送落点，现身后有短暂脆弱窗口。",
    "MAW-17：触须预警出现时先打断吞噬目标；体型扩大有封顶。",
    "SERAPH-18：纳米重构有明确读条；酸液重伤或打破修复信标可阻断治疗。",
    "HYDRA-19：亡语感染带有紫红标记，击杀感染单位可阻止额外裂变。",
    "NEXUS-20：青色折跃门会召来护卫；优先摧毁门锚阻止增援。",
];

#[must_use]
pub fn script_for(boss: BossId) -> Option<&'static BossEncounterScript> {
    SCRIPTS.iter().find(|script| script.boss == boss)
}

pub const PHASE_HINTS: [[&str; 3]; 20] = [
    [
        "P1｜三连自机狙：跟随红线预告移动，冲刺后避开尾迹星弹。",
        "P2｜交叉穿刺：辨认斜线交点，在交叉前横切预留走廊。",
        "P3｜超频音爆：双螺旋与环震分层释放，留出走廊再穿越。",
    ],
    [
        "P1｜定点重锤：两道扩散震环留有缺口，跟随缺口绕出冲击区。",
        "P2｜护卫弹射：先处理四枚护卫球，避免它们被震波转成追踪陨石。",
        "P3｜三拍震波：外扩与内收交替，落石预警出现后立即换到空带。",
    ],
    [
        "P1｜交替泥沼：两片重力场轮流扩张，慢速菱形弹网之间留有通路。",
        "P2｜双色时间带：高速带会加速子弹，先看折射墙再选慢带穿行。",
        "P3｜滴答脉冲：停弹后会重新瞄准，脉冲结束前持续改变位置。",
    ],
    [
        "P1｜幼体孵化：母巢张口后出现四只追踪幼体，优先清掉近身幼体。",
        "P2｜卵荚布设：地面标记会延迟破壳，转火卵荚并避开扇形喷发。",
        "P3｜狂暴产卵：双螺旋掩护精英幼体波，拉开幼体与弹幕的夹角。",
    ],
    [
        "P1｜正向回旋：先读扫掠弧再穿过风刃之间的宽缺口。",
        "P2｜正逆双扫：两段弧线依次落下，中心涡流散射前不要停在中线。",
        "P3｜飓风柱：中线风幕与双镰交替扫场，按提示切换左右走廊。",
    ],
    [
        "P1｜孢子云：云团会吸收普通弹，清除云团后再对菌皇集中输出。",
        "P2｜瘴气走廊：沿未被云墙覆盖的通道移动，云团可被元素攻击引爆。",
        "P3｜毒雾领域：孢子云引爆前会逐团预警，利用空隙穿过毒弹环。",
    ],
    [
        "P1｜猩红虹吸：血仆与本体之间的连线可被打断，留意抛物血滴。",
        "P2｜双血链：横移拉断追踪连线，可在反噬前先破坏血晶核。",
        "P3｜血月十字：十字激光有读条，切到未覆盖的扇区躲避花瓣弹。",
    ],
    [
        "P1｜重炮扑击：红线锁定后侧闪，冲锋结束前不要回到路径上。",
        "P2｜红温三连：每段折返都有独立预警，阀门破坏后易伤窗口更长。",
        "P3｜熔核暴走：火环与熔岩雨分层出现，靠近前先确认落点。",
    ],
    [
        "P1｜定时爆弹：引信圈倒计时结束才爆炸，可推开炸弹使其伤敌。",
        "P2｜新星十字：十字臂之间的安全角清晰可见，爆前优先拆引信。",
        "P3｜临界坍缩：终局半径封顶，沿远端缺口离开而非贴近核心。",
    ],
    [
        "P1｜红线穿刺：瞄准锁定后立刻侧移，撞墙时会出现可反击窗口。",
        "P2｜折射冲锋：沿完整折线路径移动，避开每次转向的交点。",
        "P3｜幻影枪阵：确认本体红线与两道幻影的交叉顺序再切线。",
    ],
    [
        "P1｜引斥脉冲：蓝色吸引与橙色排斥交替，环弹预留了安全通道。",
        "P2｜双磁极：两极之间会弯折弹道，保持远离磁极连线。",
        "P3｜电磁风暴：极性翻转有节拍提示，绕开旋转雷球的内圈。",
    ],
    [
        "P1｜三镜环绕：棱镜折射路径可见，优先打碎外环镜片。",
        "P2｜多段折光：沿折线的安全间隙换位，不要横穿激光交点。",
        "P3｜万花筒：镜片旋转加速，利用被摧毁棱镜留下的空缺。",
    ],
    [
        "P1｜霜扇：冰锥预警表示寒意范围，及时离开避免叠加冻结。",
        "P2｜冰棱栅栏：三道激光分段落下，沿尚未封闭的纵向通路移动。",
        "P3｜绝对零度：慢速雪弹间留有通路，热能攻击可提前破冰。",
    ],
    [
        "P1｜狙击准星：红框锁定后预测发射，持续改变方向可避开束线。",
        "P2｜侧翼浮炮：两道准星交叉前先拆雷达，勿停在三角中心。",
        "P3｜天眼齐射：按三轮锁定节拍分段横移，再处理追踪导弹。",
    ],
    [
        "P1｜三盾阵面：观察旋转缺口并用酸液或电弧高效破盾。",
        "P2｜交替窗口：弧形掩体轮流开放，击破任一重盾制造撤退口。",
        "P3｜核心暴露：盾牌脱离后扩大扫射，沿侧方缺口接近核心。",
    ],
    [
        "P1｜相位伏击：紫色裂隙标出落点，现身后短暂稳态最适合反击。",
        "P2｜真假幻象：带金边的裂隙对应真身，穿墙回旋弹不要追尾。",
        "P3｜量子乱流：延迟雷线按闪现次序引爆，先离开旧星轨。",
    ],
    [
        "P1｜吞噬触须：0.6 秒连线期间击杀猎物可阻止其成长。",
        "P2｜锥形吸气：靠外侧绕开吞噬流，吞噬后腐蚀吐息有明显预警。",
        "P3｜虚空暴食：巨口拍击后留出反击窗，体型不会超过安全上限。",
    ],
    [
        "P1｜修复信标：信标可被击毁，断开连线后治疗随之停止。",
        "P2｜纳米重构：0.9 秒读条期间用酸液重伤或失衡打断。",
        "P3｜生命共鸣：圣光线会沿连线扫射，切开连线或绕到外缘。",
    ],
    [
        "P1｜亡语感染：紫红裂纹标记感染单位，腐蚀或冰霜净化其裂变。",
        "P2｜火冰双头：先处理一侧弱点，避免双头夹击同时覆盖通道。",
        "P3｜裂变终章：只出现受控分裂体，逐个清理并追踪主核标记。",
    ],
    [
        "P1｜折跃门：青色门锚先于护卫出现，优先拆门阻止增援。",
        "P2｜空间置换：观察激光预警再调整位置，别留在交换落点。",
        "P3｜维度总攻：四门同步开火但保留公共安全走廊，逐门击毁破防。",
    ],
];

#[cfg(test)]
mod tests {
    use super::{
        script_for, BossEncounterScript, BossPhaseScript, PatternSpec, PHASE_HINTS, SCRIPTS,
    };
    use crate::script::PatternKind;
    use starsweep_content::{BossId, BOSS_SPECS};
    use starsweep_math::ARENA_W;

    const SHIP_RADIUS: f32 = 8.0;

    fn phase_patterns(phase: BossPhaseScript) -> [PatternSpec; 2] {
        [
            phase.primary,
            phase.secondary.expect("each phase has a secondary pattern"),
        ]
    }

    fn phases(encounter: BossEncounterScript) -> [BossPhaseScript; 3] {
        [
            encounter.phase_one,
            encounter.phase_two,
            encounter.phase_three,
        ]
    }

    fn lane_is_inside_arena(pattern: PatternSpec) -> bool {
        let center = u32::from(pattern.safe_lane_center_permille);
        let width = u32::from(pattern.safe_lane_width_permille);
        center <= 1_000 && center * 2 >= width && (1_000 - center) * 2 >= width
    }

    fn boundary_pattern(center: u16, width: u16) -> PatternSpec {
        PatternSpec::new(
            PatternKind::SafeCorridor,
            1,
            1,
            1,
            1,
            0.0,
            0.0,
            0.0,
            center,
            width,
        )
    }

    macro_rules! boss_contract_tests {
        ($phase_test:ident, $sequence_test:ident, $safety_test:ident, $parts_test:ident, $index:expr) => {
            #[test]
            fn $phase_test() {
                let encounter = SCRIPTS[$index];
                let phases = phases(encounter);
                let attack_patterns = phases.map(phase_patterns);
                let all_patterns = [
                    attack_patterns[0][0],
                    attack_patterns[0][1],
                    attack_patterns[1][0],
                    attack_patterns[1][1],
                    attack_patterns[2][0],
                    attack_patterns[2][1],
                ];
                assert_ne!(phases[0].primary.kind, phases[1].primary.kind);
                assert_ne!(phases[0].primary.kind, phases[2].primary.kind);
                assert_ne!(phases[1].primary.kind, phases[2].primary.kind);
                for (index, pattern) in all_patterns.iter().enumerate() {
                    assert!(!all_patterns[index + 1..].contains(pattern));
                }
            }

            #[test]
            fn $sequence_test() {
                let phases = phases(SCRIPTS[$index]);
                assert!(phases[0].damage_permille < phases[1].damage_permille);
                assert!(phases[1].damage_permille < phases[2].damage_permille);
                assert!(phases[0].speed_permille < phases[1].speed_permille);
                assert!(phases[1].speed_permille < phases[2].speed_permille);
                assert_ne!(phase_patterns(phases[0]), phase_patterns(phases[1]));
                assert_ne!(phase_patterns(phases[1]), phase_patterns(phases[2]));
                let primary_durations = phases.map(|phase| {
                    (
                        phase.primary.telegraph_ticks,
                        phase.primary.active_ticks,
                        phase.primary.cooldown_ticks,
                    )
                });
                assert_ne!(primary_durations[0], primary_durations[1]);
                assert_ne!(primary_durations[0], primary_durations[2]);
                assert_ne!(primary_durations[1], primary_durations[2]);
                let hazard_geometry = phases.map(|phase| {
                    (
                        phase.primary.radius,
                        phase.primary.safe_lane_center_permille,
                        phase.primary.safe_lane_width_permille,
                    )
                });
                assert_ne!(hazard_geometry[0], hazard_geometry[1]);
                assert_ne!(hazard_geometry[0], hazard_geometry[2]);
                assert_ne!(hazard_geometry[1], hazard_geometry[2]);
            }

            #[test]
            fn $safety_test() {
                let encounter = SCRIPTS[$index];
                for phase in phases(encounter) {
                    for pattern in phase_patterns(phase) {
                        assert!(pattern.is_valid(ARENA_W, SHIP_RADIUS));
                        assert!(lane_is_inside_arena(pattern));
                        let lane_width =
                            ARENA_W * f32::from(pattern.safe_lane_width_permille) / 1_000.0;
                        assert!(lane_width >= 2.8 * SHIP_RADIUS);
                        assert!(pattern.radius >= 0.0 && pattern.radius <= 800.0);
                    }
                }
            }

            #[test]
            fn $parts_test() {
                let encounter = SCRIPTS[$index];
                assert!((1..=4).contains(&encounter.part_count));
                let parts = &encounter.parts[..usize::from(encounter.part_count)];
                for (index, part) in parts.iter().enumerate() {
                    assert!(part.is_valid());
                    assert!(!parts[index + 1..].iter().any(|other| other.id == part.id));
                }
            }
        };
    }

    boss_contract_tests!(
        apex01_has_three_distinct_phase_attacks,
        apex01_escalates_damage_speed_and_pattern_sequence,
        apex01_patterns_keep_safe_lanes_inside_bounds,
        apex01_breakable_wings_are_valid_and_unique,
        0
    );
    boss_contract_tests!(
        titan02_has_three_distinct_phase_attacks,
        titan02_escalates_damage_speed_and_pattern_sequence,
        titan02_patterns_keep_safe_lanes_inside_bounds,
        titan02_breakable_hammers_are_valid_and_unique,
        1
    );
    boss_contract_tests!(
        chrono03_has_three_distinct_phase_attacks,
        chrono03_escalates_damage_speed_and_pattern_sequence,
        chrono03_patterns_keep_safe_lanes_inside_bounds,
        chrono03_breakable_gear_is_valid_and_unique,
        2
    );
    boss_contract_tests!(
        brood04_has_three_distinct_phase_attacks,
        brood04_escalates_damage_speed_and_pattern_sequence,
        brood04_patterns_keep_safe_lanes_inside_bounds,
        brood04_breakable_sacs_are_valid_and_unique,
        3
    );
    boss_contract_tests!(
        cyclone05_has_three_distinct_phase_attacks,
        cyclone05_escalates_damage_speed_and_pattern_sequence,
        cyclone05_patterns_keep_safe_lanes_inside_bounds,
        cyclone05_breakable_blades_are_valid_and_unique,
        4
    );

    #[test]
    fn act_order_matches_the_first_five_content_bosses() {
        for (script, spec) in SCRIPTS.iter().zip(BOSS_SPECS.iter()) {
            assert_eq!(script.boss, spec.id);
        }
    }

    #[test]
    fn every_encounter_passes_the_shared_validation_contract() {
        for script in SCRIPTS {
            assert!(script.is_valid(ARENA_W, SHIP_RADIUS));
        }
    }

    #[test]
    fn phase_hints_are_present_and_distinct_per_boss() {
        for hints in PHASE_HINTS {
            assert!(hints.iter().all(|hint| !hint.trim().is_empty()));
            assert_ne!(hints[0], hints[1]);
            assert_ne!(hints[0], hints[2]);
            assert_ne!(hints[1], hints[2]);
        }
    }

    #[test]
    fn encounter_lookup_returns_only_act_one_bosses() {
        for script in SCRIPTS {
            assert_eq!(script_for(script.boss), Some(&script));
        }
        assert!(script_for(BossId::Miasma06).is_none());
    }

    #[test]
    fn all_phases_use_supported_pattern_kinds() {
        let supported = [
            PatternKind::RingScatter,
            PatternKind::TwinSpiral,
            PatternKind::AimedFan,
            PatternKind::CrossGrid,
            PatternKind::DelayedBurst,
            PatternKind::GravityArc,
            PatternKind::RefractingWall,
            PatternKind::SweepLaser,
            PatternKind::CrossLaserCage,
            PatternKind::HomingOrbs,
            PatternKind::DelayedMinefield,
            PatternKind::WaveCurtain,
            PatternKind::BlackHolePull,
            PatternKind::SafeCorridor,
        ];
        for script in SCRIPTS {
            for phase in phases(script) {
                assert!(supported.contains(&phase.primary.kind));
                assert!(supported.contains(&phase.secondary.expect("secondary pattern").kind));
            }
        }
    }

    #[test]
    fn minimum_safe_lane_width_meets_the_ship_clearance_threshold() {
        let pattern = boundary_pattern(500, 50);
        assert!(pattern.has_guaranteed_ship_corridor(ARENA_W, SHIP_RADIUS));
        assert!(pattern.is_valid(ARENA_W, SHIP_RADIUS));
        assert!(lane_is_inside_arena(pattern));
    }

    #[test]
    fn lane_narrower_than_ship_clearance_is_rejected() {
        let pattern = boundary_pattern(500, 49);
        assert!(!pattern.has_guaranteed_ship_corridor(ARENA_W, SHIP_RADIUS));
        assert!(!pattern.is_valid(ARENA_W, SHIP_RADIUS));
    }

    #[test]
    fn safe_lane_can_touch_the_left_arena_edge() {
        assert!(lane_is_inside_arena(boundary_pattern(25, 50)));
        assert!(!lane_is_inside_arena(boundary_pattern(24, 50)));
    }

    #[test]
    fn safe_lane_can_touch_the_right_arena_edge() {
        assert!(lane_is_inside_arena(boundary_pattern(975, 50)));
        assert!(!lane_is_inside_arena(boundary_pattern(976, 50)));
    }

    #[test]
    fn lane_center_and_width_cannot_extend_past_arena_limits() {
        assert!(lane_is_inside_arena(boundary_pattern(500, 1_000)));
        assert!(!lane_is_inside_arena(boundary_pattern(500, 1_001)));
        assert!(!lane_is_inside_arena(boundary_pattern(1_001, 1)));
    }

    #[test]
    fn pattern_projectile_and_radius_limits_are_enforced() {
        let mut pattern = boundary_pattern(500, 50);
        pattern.projectile_count = 64;
        pattern.speed = 2_000.0;
        pattern.damage = 10_000.0;
        pattern.radius = 800.0;
        assert!(pattern.is_valid(ARENA_W, SHIP_RADIUS));

        pattern.projectile_count = 65;
        assert!(!pattern.is_valid(ARENA_W, SHIP_RADIUS));
        pattern.projectile_count = 1;
        pattern.radius = 800.1;
        assert!(!pattern.is_valid(ARENA_W, SHIP_RADIUS));
    }
}
