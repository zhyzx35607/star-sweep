//! Bounded deterministic runtime for the complete 18-weapon arsenal.

use starsweep_content::{weapon_spec, WeaponId, WeaponSpec};

use crate::{Element, Vec2};

pub mod fusions;
mod group_01_06;
mod group_07_12;
mod group_13_18;

pub use fusions::{fusion_for, fusion_spec, FusionEffect, FusionId, FusionSpec, WEAPON_FUSIONS};

pub const MAX_WEAPON_EVENTS: usize = 32;
pub const MAX_WEAPON_TARGETS: usize = 8;
pub const WEAPON_POWER_MAX: u16 = 2_700;
pub const WEAPON_RATE_MAX: u8 = 36;
pub const WEAPON_RATE_DAMAGE_BONUS_BASIS_POINTS: u16 = 350;
pub const WEAPON_RATE_CADENCE_BASIS_POINTS: u16 = 150;
pub const WEAPON_POWER_PER_LEVEL: f32 = 1.0526;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeaponTarget {
    pub position: Vec2,
    pub velocity: Vec2,
    pub hit_points: f32,
    pub rank: u8,
    pub flags: u16,
}

impl WeaponTarget {
    /// Number of thermal DoT applications currently stacked on this target,
    /// encoded in bits 3–5 of `flags` by the simulation bridge.
    #[must_use]
    pub const fn thermal_stacks(self) -> u8 {
        ((self.flags >> 3) & 0b111) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponFrame {
    pub tick: u64,
    pub owner: u8,
    pub weapon: WeaponId,
    pub position: Vec2,
    pub aim: Vec2,
    pub targets: [Option<WeaponTarget>; MAX_WEAPON_TARGETS],
    pub target_count: u8,
    pub power_level: u16,
    pub rate_level: u8,
    pub power_buff_permille: u16,
    pub rate_buff_permille: u16,
    pub slot_damage_permille: u16,
    pub overdrive: bool,
    pub evolution_unlocked: bool,
    pub fusion: Option<FusionId>,
    pub fusion_partner: Option<WeaponId>,
}

impl Default for WeaponFrame {
    fn default() -> Self {
        Self {
            tick: 0,
            owner: 0,
            weapon: WeaponId::W01Ricochet,
            position: Vec2::ZERO,
            aim: Vec2::new(0.0, -1.0),
            targets: [None; MAX_WEAPON_TARGETS],
            target_count: 0,
            power_level: 1,
            rate_level: 1,
            power_buff_permille: 1_000,
            rate_buff_permille: 1_000,
            slot_damage_permille: 1_000,
            overdrive: false,
            evolution_unlocked: false,
            fusion: None,
            fusion_partner: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeaponState {
    pub cooldown_ticks: u16,
    pub charge_ticks: u16,
    pub heat_permille: u16,
    pub activations: u32,
    pub orbit_phase: u8,
    pub ricochets: u16,
    pub captured_ordnance: u16,
    pub active_evolution: bool,
    pub active_overdrive: bool,
}

impl WeaponState {
    pub fn write_state(&self, mut write: impl FnMut(u64)) {
        write(u64::from(self.cooldown_ticks));
        write(u64::from(self.charge_ticks));
        write(u64::from(self.heat_permille));
        write(u64::from(self.activations));
        write(u64::from(self.orbit_phase));
        write(u64::from(self.ricochets));
        write(u64::from(self.captured_ordnance));
        write(u64::from(self.active_evolution));
        write(u64::from(self.active_overdrive));
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AreaKind {
    Explosion,
    FlameCone,
    AcidPool,
    TimeDome,
    SawArc,
    Singularity,
    Shockwave,
    NuclearZone,
    ChainArc,
    BladeArc,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldKind {
    BoostLine,
    OrbitDrones,
    TimeSlow,
    InfernoTower,
    Bubble,
    BlackHole,
    HolyWard,
    TeslaNet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeaponEvent {
    Projectile {
        weapon: WeaponId,
        owner: u8,
        position: Vec2,
        velocity: Vec2,
        homing_target: Option<Vec2>,
        radius: f32,
        damage: f64,
        element: Option<Element>,
        penetration: u8,
        wall_bounces: Option<u16>,
        homing_turn_permille: u16,
        lifespan_ticks: Option<u32>,
        ricochet_split_every: u8,
        ricochet_child_damage_permille: u16,
        momentum_refraction: bool,
        impact_cluster: bool,
        lightning_on_kill: bool,
    },
    Beam {
        weapon: WeaponId,
        owner: u8,
        start: Vec2,
        end: Vec2,
        width: f32,
        damage: f64,
        element: Option<Element>,
        penetration: u8,
    },
    Area {
        weapon: WeaponId,
        owner: u8,
        kind: AreaKind,
        center: Vec2,
        aim: Vec2,
        radius: f32,
        damage: f64,
        element: Option<Element>,
        duration_ticks: u16,
        stagger: f64,
    },
    /// A one-shot area that becomes active only after its authoritative tick delay.
    DelayedArea {
        weapon: WeaponId,
        owner: u8,
        delay_ticks: u16,
        kind: AreaKind,
        center: Vec2,
        aim: Vec2,
        radius: f32,
        damage: f64,
        element: Option<Element>,
        duration_ticks: u16,
        stagger: f64,
    },
    Field {
        weapon: WeaponId,
        owner: u8,
        kind: FieldKind,
        start: Vec2,
        end: Vec2,
        radius: f32,
        duration_ticks: u16,
        magnitude_permille: u16,
        element: Option<Element>,
    },
    Shield {
        weapon: WeaponId,
        owner: u8,
        center: Vec2,
        radius: f32,
        block_charges: u8,
        damage: f64,
        element: Option<Element>,
    },
    Nuke {
        weapon: WeaponId,
        owner: u8,
        target: Vec2,
        radius: f32,
        damage: f64,
        stagger: f64,
        squad_slot: u8,
    },
    Fusion {
        id: FusionId,
        owner: u8,
        center: Vec2,
        target: Vec2,
        damage: f64,
        radius: f32,
        duration_ticks: u16,
    },
}

impl WeaponEvent {
    #[must_use]
    pub const fn weapon(self) -> WeaponId {
        match self {
            Self::Projectile { weapon, .. }
            | Self::Beam { weapon, .. }
            | Self::Area { weapon, .. }
            | Self::DelayedArea { weapon, .. }
            | Self::Field { weapon, .. }
            | Self::Shield { weapon, .. }
            | Self::Nuke { weapon, .. } => weapon,
            Self::Fusion { id, .. } => id.trigger_weapon(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeaponEmission {
    events: [Option<WeaponEvent>; MAX_WEAPON_EVENTS],
    len: u8,
}

impl WeaponEmission {
    pub fn push(&mut self, event: WeaponEvent) -> bool {
        let index = usize::from(self.len);
        if index >= MAX_WEAPON_EVENTS {
            return false;
        }
        self.events[index] = Some(event);
        self.len += 1;
        true
    }

    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<WeaponEvent> {
        self.events.get(index).copied().flatten()
    }

    pub fn iter(&self) -> impl Iterator<Item = WeaponEvent> + '_ {
        self.events[..self.len()].iter().flatten().copied()
    }
}

/// Advances one selected weapon on the fixed simulation tick. Cooldowns are
/// orthogonal to power, while strength/rate improves both output and cadence.
pub fn tick_weapon(state: &mut WeaponState, frame: WeaponFrame) -> Option<WeaponEmission> {
    if !valid_frame(frame) {
        return None;
    }
    state.active_overdrive = frame.overdrive;
    state.active_evolution = frame.evolution_unlocked;
    if state.cooldown_ticks > 0 {
        state.cooldown_ticks -= 1;
        if state.cooldown_ticks > 0 {
            state.charge_ticks = state.charge_ticks.saturating_add(1);
            return None;
        }
    }

    let spec = weapon_spec(frame.weapon);
    let rate = u32::from(frame.rate_level.clamp(1, WEAPON_RATE_MAX) - 1);
    let rate_bonus = u32::from(WEAPON_RATE_DAMAGE_BONUS_BASIS_POINTS) * rate;
    let power_level = frame.power_level.clamp(1, WEAPON_POWER_MAX);
    let power_multiplier = power_multiplier(power_level);
    let mut damage = f64::from(spec.base_damage) * power_multiplier;
    damage *= f64::from(10_000 + rate_bonus) / 10_000.0;
    damage *= f64::from(frame.power_buff_permille.clamp(500, 4_000)) / 1_000.0;
    damage *= f64::from(frame.slot_damage_permille.clamp(100, 1_500)) / 1_000.0;
    if frame.evolution_unlocked {
        let evolution_multiplier = spec.evolution.damage_permille.clamp(1, 4_000);
        damage *= f64::from(evolution_multiplier) / 1_000.0;
    }
    if frame.overdrive {
        damage *= 1.5;
    }
    if !damage.is_finite() {
        return None;
    }
    damage = damage.clamp(0.01, 1.0e100);

    let cadence_bonus_permille = u32::from(WEAPON_RATE_CADENCE_BASIS_POINTS) * rate / 10;
    let rate_permille = (1_000_u32
        + cadence_bonus_permille
        + u32::from(frame.rate_buff_permille.clamp(500, 4_000)).saturating_sub(1_000))
    .min(4_000);
    let mut cooldown = (u32::from(spec.cooldown_ticks) * 1_000 / rate_permille.max(1))
        .min(u32::from(u16::MAX - 1)) as u16;
    cooldown = cooldown.saturating_add(1);
    if frame.overdrive {
        cooldown = (u32::from(cooldown) * 2 / 3).max(1) as u16;
    }
    state.cooldown_ticks = cooldown.max(1);
    if frame.weapon != WeaponId::W17Blade {
        state.charge_ticks = 0;
    }
    state.activations = state.activations.saturating_add(1);
    let mut emission = WeaponEmission::default();
    match frame.weapon as usize / 6 {
        0 => group_01_06::emit(*spec, frame, damage, state, &mut emission),
        1 => group_07_12::emit(*spec, frame, damage, state, &mut emission),
        _ => group_13_18::emit(*spec, frame, damage, state, &mut emission),
    }
    let fusion = frame.fusion.filter(|id| {
        frame
            .fusion_partner
            .is_some_and(|partner| fusion_for(frame.weapon, partner) == Some(*id))
    });
    if let Some(fusion) = fusion
        .map(fusion_spec)
        .filter(|fusion| fusion.id.trigger_weapon() == frame.weapon)
    {
        let _ = emission.push(WeaponEvent::Fusion {
            id: fusion.id,
            owner: frame.owner,
            center: frame.position,
            target: frame
                .targets
                .first()
                .copied()
                .flatten()
                .map_or(frame.position + frame.aim, |t| t.position),
            damage: damage * f64::from(fusion.damage_permille) / 1_000.0,
            radius: fusion.radius,
            duration_ticks: fusion.duration_ticks,
        });
    }
    Some(emission)
}

fn valid_frame(frame: WeaponFrame) -> bool {
    frame.position.is_finite()
        && frame.aim.is_finite()
        && frame.power_level > 0
        && frame.power_level <= WEAPON_POWER_MAX
        && frame.rate_level > 0
        && frame.rate_level <= WEAPON_RATE_MAX
        && frame.target_count as usize <= MAX_WEAPON_TARGETS
        && frame.targets[..usize::from(frame.target_count)]
            .iter()
            .flatten()
            .all(|target| {
                target.position.is_finite()
                    && target.velocity.is_finite()
                    && target.hit_points.is_finite()
            })
}

#[must_use]
pub fn power_multiplier(level: u16) -> f64 {
    let mut exponent = u32::from(level.clamp(1, WEAPON_POWER_MAX) - 1);
    let mut base = f64::from(WEAPON_POWER_PER_LEVEL);
    let mut result = 1.0_f64;
    while exponent > 0 {
        if exponent & 1 != 0 {
            result *= base;
        }
        exponent >>= 1;
        if exponent > 0 {
            base *= base;
        }
    }
    result
}

pub(crate) fn primary_target(frame: WeaponFrame) -> Option<WeaponTarget> {
    frame.targets.first().copied().flatten()
}

pub(crate) fn normalized_aim(frame: WeaponFrame) -> Vec2 {
    let aim = frame.aim.normalized();
    if aim == Vec2::ZERO {
        Vec2::new(0.0, -1.0)
    } else {
        aim
    }
}

pub(crate) fn element_for(spec: WeaponSpec) -> Option<Element> {
    let bits = spec.element_mask;
    if bits & starsweep_content::ELEMENT_THERMAL != 0 {
        Some(Element::Thermal)
    } else if bits & starsweep_content::ELEMENT_CRYO != 0 {
        Some(Element::Cryo)
    } else if bits & starsweep_content::ELEMENT_CORROSIVE != 0 {
        Some(Element::Corrosive)
    } else if bits & starsweep_content::ELEMENT_VOLT != 0 {
        Some(Element::Volt)
    } else if bits & starsweep_content::ELEMENT_GRAVITY != 0 {
        Some(Element::Gravity)
    } else if bits & starsweep_content::ELEMENT_RADIANT != 0 {
        Some(Element::Radiant)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{
        power_multiplier, tick_weapon, WeaponEvent, WeaponFrame, WeaponState, WeaponTarget,
        MAX_WEAPON_TARGETS, WEAPON_FUSIONS,
    };
    use starsweep_content::WeaponId;
    use starsweep_math::Vec2;

    #[test]
    fn all_eighteen_weapon_cooldowns_fire_and_evolutions_remain_weapon_specific() {
        for id in WeaponId::ALL.iter().copied() {
            let mut state = WeaponState::default();
            let mut targets = [None; MAX_WEAPON_TARGETS];
            targets[0] = Some(WeaponTarget {
                position: Vec2::new(220.0, 300.0),
                velocity: Vec2::ZERO,
                hit_points: 100.0,
                rank: 2,
                flags: 0,
            });
            let frame = WeaponFrame {
                weapon: id,
                targets,
                target_count: 1,
                ..WeaponFrame::default()
            };
            let output = tick_weapon(&mut state, frame).unwrap();
            assert!(!output.is_empty(), "{id}");
            assert!(state.cooldown_ticks > 0);
        }
    }

    #[test]
    fn every_one_of_the_eighteen_evolutions_changes_live_attack_output() {
        let mut targets = [None; MAX_WEAPON_TARGETS];
        targets[0] = Some(WeaponTarget {
            position: Vec2::new(220.0, 300.0),
            velocity: Vec2::new(3.0, 4.0),
            hit_points: 10_000.0,
            rank: 3,
            flags: 0,
        });
        for weapon in WeaponId::ALL {
            let frame = WeaponFrame {
                weapon: *weapon,
                targets,
                target_count: 1,
                evolution_unlocked: false,
                ..WeaponFrame::default()
            };
            let mut normal_state = WeaponState::default();
            let normal = tick_weapon(&mut normal_state, frame).unwrap();
            let mut evolved_state = WeaponState::default();
            let evolved = tick_weapon(
                &mut evolved_state,
                WeaponFrame {
                    evolution_unlocked: true,
                    ..frame
                },
            )
            .unwrap();
            assert_ne!(
                normal, evolved,
                "{weapon} evolution must change emitted combat data"
            );
        }
    }

    #[test]
    fn all_twelve_valid_weapon_pairs_emit_a_real_fusion_event_and_mismatches_do_not() {
        for fusion in WEAPON_FUSIONS {
            let trigger = fusion.id.trigger_weapon();
            let partner = if fusion.first == trigger {
                fusion.second
            } else {
                fusion.first
            };
            let frame = WeaponFrame {
                weapon: trigger,
                fusion: Some(fusion.id),
                fusion_partner: Some(partner),
                ..WeaponFrame::default()
            };
            let mut state = WeaponState::default();
            let emitted = tick_weapon(&mut state, frame).unwrap();
            assert!(emitted.iter().any(|event| matches!(
                event,
                WeaponEvent::Fusion { id, .. } if id == fusion.id
            )));

            let mut state = WeaponState::default();
            let mismatch = tick_weapon(
                &mut state,
                WeaponFrame {
                    fusion_partner: None,
                    ..frame
                },
            )
            .unwrap();
            assert!(!mismatch
                .iter()
                .any(|event| matches!(event, WeaponEvent::Fusion { .. })));

            if trigger != partner {
                let mut state = WeaponState::default();
                let non_trigger = tick_weapon(
                    &mut state,
                    WeaponFrame {
                        weapon: partner,
                        fusion_partner: Some(trigger),
                        ..frame
                    },
                )
                .unwrap();
                assert!(!non_trigger
                    .iter()
                    .any(|event| matches!(event, WeaponEvent::Fusion { .. })));
            }
        }
    }

    #[test]
    fn power_and_rate_growth_are_strictly_monotonic_over_the_practical_balance_band() {
        let mut previous = 0.0;
        for level in 1..=2_700 {
            let current = power_multiplier(level);
            assert!(current > previous);
            previous = current;
        }
        assert!(power_multiplier(36) > power_multiplier(35));
    }

    #[test]
    fn weapon_rate_level_thirty_six_is_a_fifty_two_point_five_percent_cadence_gain() {
        let mut base = WeaponState::default();
        let mut upgraded = WeaponState::default();
        let _ = tick_weapon(&mut base, WeaponFrame::default()).unwrap();
        let _ = tick_weapon(
            &mut upgraded,
            WeaponFrame {
                rate_level: 36,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        assert!(upgraded.cooldown_ticks < base.cooldown_ticks);
        assert_eq!(upgraded.cooldown_ticks, 28);
    }

    #[test]
    fn w1_level_eleven_refraction_increases_radius_and_refracts_after_a_wall_bounce() {
        let mut state = WeaponState::default();
        let normal = tick_weapon(&mut state, WeaponFrame::default()).unwrap();
        let normal = normal
            .iter()
            .find_map(|event| match event {
                WeaponEvent::Projectile {
                    velocity, radius, ..
                } => Some((velocity, radius)),
                _ => None,
            })
            .unwrap();

        state.cooldown_ticks = 0;
        let refracted = tick_weapon(
            &mut state,
            WeaponFrame {
                rate_level: 11,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        let refracted = refracted
            .iter()
            .find_map(|event| match event {
                WeaponEvent::Projectile {
                    velocity,
                    radius,
                    momentum_refraction,
                    ..
                } => Some((velocity, radius, momentum_refraction)),
                _ => None,
            })
            .unwrap();

        // Refraction accelerates the projectile only when it hits a wall.
        // Applying the speed gain at spawn shortens its pre-bounce target
        // overlap and can reduce real damage at this upgrade milestone.
        assert!((refracted.0.length() / normal.0.length() - 1.0).abs() < 0.001);
        assert!(refracted.2);
        assert!((refracted.1 / normal.1 - 1.12).abs() < 0.001);
    }

    #[test]
    fn w1_level_thirty_two_emits_a_homing_piercing_super_ball_every_fifth_shot() {
        let mut targets = [None; MAX_WEAPON_TARGETS];
        targets[0] = Some(WeaponTarget {
            position: Vec2::new(240.0, 280.0),
            velocity: Vec2::new(1.0, 2.0),
            hit_points: 1_000.0,
            rank: 0,
            flags: 0,
        });
        let frame = WeaponFrame {
            rate_level: 32,
            targets,
            target_count: 1,
            ..WeaponFrame::default()
        };
        let mut state = WeaponState {
            activations: 4,
            ..WeaponState::default()
        };
        let fifth_shot = tick_weapon(&mut state, frame).unwrap();
        let (radius, damage, penetration, homing_target, homing_turn_permille) = fifth_shot
            .iter()
            .find_map(|event| match event {
                WeaponEvent::Projectile {
                    radius,
                    damage,
                    penetration,
                    homing_target,
                    homing_turn_permille,
                    ..
                } => Some((
                    radius,
                    damage,
                    penetration,
                    homing_target,
                    homing_turn_permille,
                )),
                _ => None,
            })
            .unwrap();
        assert_eq!(state.activations, 5);
        assert!(radius >= 10.0);
        assert!(damage > f64::from(super::weapon_spec(WeaponId::W01Ricochet).base_damage));
        assert_eq!(penetration, 1);
        assert!(homing_target
            .is_some_and(|target| { (target - Vec2::new(240.12, 280.24)).length() < 0.001 }));
        assert_eq!(homing_turn_permille, 40);

        state.cooldown_ticks = 0;
        let sixth_shot = tick_weapon(&mut state, frame).unwrap();
        assert!(sixth_shot.iter().any(|event| matches!(
            event,
            WeaponEvent::Projectile {
                penetration: 0,
                homing_target: None,
                ..
            }
        )));
    }

    #[test]
    fn invalid_frame_and_overdrive_cadence_are_bounded() {
        let mut state = WeaponState::default();
        assert!(tick_weapon(
            &mut state,
            WeaponFrame {
                power_level: 0,
                ..WeaponFrame::default()
            }
        )
        .is_none());
        let normal = tick_weapon(&mut state, WeaponFrame::default()).unwrap();
        let normal_cd = state.cooldown_ticks;
        state.cooldown_ticks = 0;
        let overdrive = tick_weapon(
            &mut state,
            WeaponFrame {
                overdrive: true,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        assert!(state.cooldown_ticks < normal_cd);
        assert!(normal.len() <= super::MAX_WEAPON_EVENTS);
        assert!(overdrive.len() <= super::MAX_WEAPON_EVENTS);
    }
}
