use starsweep_content::WeaponAction;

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
        WeaponAction::BoostLine => {
            let half_length = spec.range.min(700.0) * 0.5;
            let center = frame.position + aim * (half_length * 0.6);
            let perpendicular = Vec2::new(-aim.y, aim.x) * (spec.radius * 1.2);
            let duration = if frame.evolution_unlocked { 270 } else { 240 };
            for gate in 0..if frame.evolution_unlocked { 2 } else { 1 } {
                let offset = if gate == 0 {
                    -perpendicular
                } else {
                    perpendicular
                };
                let _ = out.push(WeaponEvent::Field {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: FieldKind::BoostLine,
                    start: center - aim * half_length + offset,
                    end: center + aim * half_length + offset,
                    radius: 12.0,
                    duration_ticks: duration,
                    magnitude_permille: 1_250,
                    element,
                });
            }
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::Shockwave,
                center,
                aim,
                radius: 26.0,
                damage: damage * 0.3,
                element,
                duration_ticks: 1,
                stagger: damage * 0.2,
            });
        }
        WeaponAction::SawOrbit => {
            state.orbit_phase = state.orbit_phase.wrapping_add(7);
            let saw_count: u8 = if frame.evolution_unlocked { 3 } else { 1 };
            for saw in 0..saw_count {
                let phase = (f32::from(saw) - f32::from(saw_count - 1) * 0.5) * 0.8;
                let orbit = Vec2::new(phase.sin(), -phase.cos());
                let center = frame.position + orbit * spec.range.min(90.0);
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::SawArc,
                    center,
                    aim: normalized_orbit(orbit),
                    radius: spec.radius,
                    damage: damage / f64::from(saw_count),
                    element,
                    duration_ticks: 12,
                    stagger: damage * 0.3,
                });
                if frame.evolution_unlocked && state.activations % 3 == 0 {
                    let _ = out.push(WeaponEvent::Projectile {
                        weapon: spec.id,
                        owner: frame.owner,
                        position: center,
                        velocity: aim * spec.projectile_speed,
                        homing_target: None,
                        radius: 7.0,
                        damage: damage * 0.45,
                        element,
                        penetration: 1,
                        wall_bounces: Some(2),
                        homing_turn_permille: 0,
                        lifespan_ticks: Some(144),
                        ricochet_split_every: 0,
                        ricochet_child_damage_permille: 0,
                    });
                }
            }
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::OrbitDrones,
                start: frame.position,
                end: frame.position,
                radius: 82.0,
                duration_ticks: 2,
                magnitude_permille: 0,
                element,
            });
        }
        WeaponAction::AcidPool => {
            let target = primary_target(frame)
                .map_or(frame.position + aim * spec.range, |target| {
                    target.position + target.velocity * 0.12
                });
            let pool_radius = spec.radius.min(180.0);
            let _ = out.push(WeaponEvent::Projectile {
                weapon: spec.id,
                owner: frame.owner,
                position: frame.position,
                velocity: (target - frame.position).normalized() * spec.projectile_speed,
                homing_target: None,
                radius: 8.0,
                damage: damage * 0.45,
                element,
                penetration: 0,
                wall_bounces: Some(0),
                homing_turn_permille: 0,
                lifespan_ticks: Some(90),
                ricochet_split_every: 0,
                ricochet_child_damage_permille: 0,
            });
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::AcidPool,
                center: target,
                aim,
                radius: pool_radius,
                damage: damage * 0.22,
                element,
                duration_ticks: 180,
                stagger: damage * 0.4,
            });
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::Bubble,
                start: target,
                end: target,
                radius: pool_radius,
                duration_ticks: 180,
                magnitude_permille: 700,
                element,
            });
            if frame.evolution_unlocked {
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::Explosion,
                    center: target,
                    aim,
                    radius: (pool_radius * 1.35).min(180.0),
                    damage: damage * 0.35,
                    element,
                    duration_ticks: 1,
                    stagger: damage * 0.7,
                });
            }
        }
        WeaponAction::TimeField => {
            let target = primary_target(frame).map_or(frame.position + aim * 120.0, |t| t.position);
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::TimeSlow,
                start: target,
                end: target,
                radius: spec.radius.min(180.0),
                duration_ticks: 180,
                magnitude_permille: if frame.evolution_unlocked { 150 } else { 400 },
                element,
            });
            if frame.evolution_unlocked {
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::Explosion,
                    center: target,
                    aim,
                    radius: spec.radius.min(180.0),
                    damage: damage * 0.75,
                    element,
                    duration_ticks: 1,
                    stagger: damage,
                });
            }
        }
        WeaponAction::InfernoTower => {
            state.heat_permille = state.heat_permille.saturating_add(120).min(1_000);
            let target =
                primary_target(frame).map_or(frame.position + aim * spec.range, |t| t.position);
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::InfernoTower,
                start: frame.position,
                end: target,
                radius: spec.radius,
                duration_ticks: spec.cooldown_ticks.min(240),
                magnitude_permille: state.heat_permille,
                element,
            });
            let towers: u8 = if frame.evolution_unlocked { 3 } else { 1 };
            for tower in 0..towers {
                let tower_target = frame.targets[usize::from(tower)].map_or(target, |t| t.position);
                let _ = out.push(WeaponEvent::Beam {
                    weapon: spec.id,
                    owner: frame.owner,
                    start: frame.position,
                    end: tower_target,
                    width: 4.0 + f32::from(state.heat_permille) / 200.0,
                    damage: damage * (0.35 + f64::from(state.heat_permille) / 1_000.0),
                    element,
                    penetration: 0,
                });
            }
            if frame.evolution_unlocked {
                state.heat_permille = state.heat_permille.saturating_sub(250);
            }
        }
        WeaponAction::BubbleTrap => {
            let target =
                primary_target(frame).map_or(frame.position + aim * spec.range, |t| t.position);
            let _ = out.push(WeaponEvent::Projectile {
                weapon: spec.id,
                owner: frame.owner,
                position: frame.position,
                velocity: (target - frame.position).normalized() * spec.projectile_speed,
                homing_target: Some(target),
                radius: spec.radius.min(28.0),
                damage: damage * 0.25,
                element,
                penetration: 0,
                wall_bounces: Some(0),
                homing_turn_permille: 120,
                lifespan_ticks: Some(150),
                ricochet_split_every: 0,
                ricochet_child_damage_permille: 0,
            });
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::Explosion,
                center: target,
                aim,
                radius: spec.radius.min(180.0),
                damage: damage * 0.8,
                element,
                duration_ticks: if frame.evolution_unlocked { 48 } else { 30 },
                stagger: damage * if frame.evolution_unlocked { 1.5 } else { 0.75 },
            });
            if frame.evolution_unlocked {
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::ChainArc,
                    center: target,
                    aim,
                    radius: 110.0,
                    damage: damage * 0.3,
                    element: Some(crate::Element::Volt),
                    duration_ticks: 1,
                    stagger: damage * 0.5,
                });
            }
        }
        _ => {}
    }
}

fn normalized_orbit(vector: Vec2) -> Vec2 {
    let normalized = vector.normalized();
    if normalized == Vec2::ZERO {
        Vec2::new(1.0, 0.0)
    } else {
        normalized
    }
}
