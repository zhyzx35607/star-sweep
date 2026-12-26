use starsweep_content::{WeaponAction, WeaponId};

use super::{
    element_for, normalized_aim, primary_target, AreaKind, FieldKind, WeaponEmission, WeaponEvent,
    WeaponFrame, WeaponState,
};
use crate::Vec2;

pub(super) fn emit(
    spec: starsweep_content::WeaponSpec,
    frame: WeaponFrame,
    damage: f64,
    state: &mut WeaponState,
    out: &mut WeaponEmission,
) {
    let aim = normalized_aim(frame);
    let element = element_for(spec);
    match spec.action {
        WeaponAction::SwarmMissiles => {
            let count: u8 = if frame.rate_level >= 26 {
                24
            } else if frame.rate_level >= 12 {
                16
            } else {
                8
            };
            for index in 0..count {
                let spread = (f32::from(index) - f32::from(count - 1) * 0.5) * 0.055;
                let direction = (aim + Vec2::new(spread, 0.0)).normalized();
                let target = primary_target(frame).map(|target| target.position);
                let _ = out.push(WeaponEvent::Projectile {
                    weapon: spec.id,
                    owner: frame.owner,
                    position: frame.position,
                    velocity: direction * spec.projectile_speed,
                    homing_target: target,
                    radius: spec.radius,
                    damage: damage / f64::from(count),
                    element,
                    penetration: 0,
                    wall_bounces: Some(0),
                    homing_turn_permille: 360,
                    lifespan_ticks: Some(180),
                    ricochet_split_every: 0,
                    ricochet_child_damage_permille: 0,
                });
            }
            if frame.evolution_unlocked {
                let _ = out.push(WeaponEvent::Field {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: FieldKind::TeslaNet,
                    start: frame.position + aim * 42.0,
                    end: frame.position + aim * spec.range.min(360.0),
                    radius: 82.0,
                    duration_ticks: 120,
                    magnitude_permille: 800,
                    element,
                });
            }
        }
        WeaponAction::BlackHole => {
            let target = primary_target(frame).map_or(frame.position + aim * 210.0, |t| t.position);
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::BlackHole,
                start: target,
                end: target,
                radius: spec.radius.min(180.0),
                duration_ticks: 144,
                magnitude_permille: if frame.evolution_unlocked {
                    1_600
                } else {
                    1_000
                },
                element,
            });
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::Singularity,
                center: target,
                aim,
                radius: spec.radius.min(180.0),
                damage: damage * 0.38,
                element,
                duration_ticks: 144,
                stagger: damage * 0.6,
            });
            if frame.evolution_unlocked {
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::Shockwave,
                    center: target,
                    aim,
                    radius: 180.0,
                    damage: damage * 1.1,
                    element: Some(crate::Element::Radiant),
                    duration_ticks: 1,
                    stagger: damage,
                });
            }
        }
        WeaponAction::HolyWard => {
            state.heat_permille = state.heat_permille.saturating_add(1_000).min(3_000);
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::HolyWard,
                start: frame.position,
                end: frame.position,
                radius: spec.radius,
                duration_ticks: 180,
                magnitude_permille: if frame.evolution_unlocked {
                    1_500
                } else {
                    1_000
                },
                element,
            });
            let _ = out.push(WeaponEvent::Shield {
                weapon: spec.id,
                owner: frame.owner,
                center: frame.position,
                radius: spec.radius,
                block_charges: if frame.evolution_unlocked { 2 } else { 1 },
                damage: damage * 0.7,
                element,
            });
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::Shockwave,
                center: frame.position,
                aim,
                radius: spec.radius,
                damage: damage * 0.48,
                element,
                duration_ticks: 1,
                stagger: damage * 0.4,
            });
        }
        WeaponAction::ChainLightning => {
            let mut previous = frame.position;
            let count = usize::from(spec.targets.min(8)).min(usize::from(frame.target_count));
            for index in 0..count {
                let Some(target) = frame.targets[index] else {
                    continue;
                };
                let _ = out.push(WeaponEvent::Beam {
                    weapon: spec.id,
                    owner: frame.owner,
                    start: previous,
                    end: target.position,
                    width: spec.radius * if frame.evolution_unlocked { 1.8 } else { 1.0 },
                    damage: damage * (0.72_f64).powi(index as i32),
                    element,
                    penetration: 1,
                });
                previous = target.position;
            }
            if frame.evolution_unlocked && count > 1 {
                let _ = out.push(WeaponEvent::Field {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: FieldKind::TeslaNet,
                    start: frame.position,
                    end: previous,
                    radius: spec.radius.min(64.0),
                    duration_ticks: 90,
                    magnitude_permille: 1_000,
                    element,
                });
            }
        }
        WeaponAction::BladeArc => {
            state.charge_ticks = state.charge_ticks.saturating_add(1).min(11);
            let charged_damage = damage * (1.0 + f64::from(state.charge_ticks) * 0.12);
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::BladeArc,
                center: frame.position + aim * spec.range.min(70.0),
                aim,
                radius: if frame.evolution_unlocked {
                    176.0
                } else {
                    spec.radius
                },
                damage: charged_damage,
                element,
                duration_ticks: 1,
                stagger: charged_damage * 1.4,
            });
            state.charge_ticks = 0;
        }
        WeaponAction::NuclearStrike => {
            let target =
                primary_target(frame).map_or(frame.position + aim * spec.range, |t| t.position);
            let radius = spec.radius.min(180.0);
            let target_health =
                primary_target(frame).map_or(damage, |t| f64::from(t.hit_points.max(0.0)));
            let capped_execute = target_health.min(damage).min(target_health * 0.65);
            let _ = out.push(WeaponEvent::Nuke {
                weapon: spec.id,
                owner: frame.owner,
                target,
                radius,
                damage: capped_execute,
                stagger: damage * 2.0,
                squad_slot: frame.owner,
            });
            let _ = out.push(WeaponEvent::Beam {
                weapon: spec.id,
                owner: frame.owner,
                start: Vec2::new(target.x, 0.0),
                end: target,
                width: 18.0,
                damage: damage * 0.25,
                element,
                penetration: 255,
            });
            for stage in 0_u8..3 {
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::NuclearZone,
                    center: target,
                    aim,
                    radius: radius * (0.45 + f32::from(stage) * 0.22),
                    damage: damage * (0.35 + f64::from(stage) * 0.12),
                    element,
                    duration_ticks: 30 + u16::from(stage) * 12,
                    stagger: damage * 0.55,
                });
            }
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::TimeSlow,
                start: target,
                end: target,
                radius,
                duration_ticks: 150,
                magnitude_permille: 400,
                element,
            });
            if frame.evolution_unlocked {
                let _ = out.push(WeaponEvent::Fusion {
                    id: super::FusionId::NuclearWinter,
                    owner: frame.owner,
                    center: target,
                    target,
                    damage: damage * 0.5,
                    radius,
                    duration_ticks: 300,
                });
            }
        }
        _ => {}
    }
    if spec.id == WeaponId::W18Nuke && !frame.evolution_unlocked {
        state.active_evolution = false;
    }
}
