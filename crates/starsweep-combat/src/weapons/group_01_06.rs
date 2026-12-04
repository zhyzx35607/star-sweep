use starsweep_content::{WeaponAction, WeaponSpec};

use super::{
    element_for, normalized_aim, primary_target, AreaKind, FieldKind, WeaponEmission, WeaponEvent,
    WeaponFrame, WeaponState,
};
use crate::Vec2;

pub(super) fn emit(
    spec: WeaponSpec,
    frame: WeaponFrame,
    damage: f64,
    state: &mut WeaponState,
    out: &mut WeaponEmission,
) {
    let aim = normalized_aim(frame);
    let element = element_for(spec);
    match spec.action {
        WeaponAction::Ricochet => {
            let evolved = frame.evolution_unlocked;
            let momentum_refraction = frame.rate_level >= 11;
            let super_ball = frame.rate_level >= 32 && state.activations % 5 == 0;
            if evolved {
                state.ricochets = 0;
            }
            let _ = out.push(WeaponEvent::Projectile {
                weapon: spec.id,
                owner: frame.owner,
                position: frame.position + aim * 14.0,
                // Momentum refraction is applied on wall contact in the core.
                // Speeding the ball up before its first bounce shortens target
                // overlap and made rate level 11 a real-DPS regression.
                velocity: aim * spec.projectile_speed,
                homing_target: if super_ball {
                    primary_target(frame).map(|target| target.position + target.velocity * 0.12)
                } else {
                    None
                },
                radius: spec.radius
                    * if super_ball {
                        2.0
                    } else if momentum_refraction {
                        1.12
                    } else {
                        1.0
                    },
                // The L32 super-ball milestone adds hit size, homing and
                // penetration while keeping W1 eternal; its damage increase
                // compensates for the larger body reaching walls sooner.
                damage: damage * if super_ball { 2.0 } else { 1.0 },
                element,
                penetration: u8::from(super_ball),
                wall_bounces: None,
                homing_turn_permille: if super_ball { 40 } else { 0 },
                lifespan_ticks: None,
                ricochet_split_every: if evolved { 6 } else { 0 },
                ricochet_child_damage_permille: 80,
                momentum_refraction,
                impact_cluster: false,
                lightning_on_kill: false,
            });
        }
        WeaponAction::FlameCone => {
            let burn_target = primary_target(frame);
            let burn_stacks = burn_target.map_or(0, |target| target.thermal_stacks());
            // `heat_permille` is a burst latch for the flame evolution. Keep it
            // latched while the target remains at five stacks so a capped DoT
            // cannot retrigger an explosion every few weapon activations.
            // The next burst is armed only after the target has fallen below
            // the threshold and builds a fresh five-stack burn.
            if !frame.evolution_unlocked || burn_stacks < 5 {
                state.heat_permille = 0;
            }
            let five_burn_stacks =
                frame.evolution_unlocked && state.heat_permille == 0 && burn_stacks >= 5;
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::FlameCone,
                center: frame.position,
                aim,
                radius: spec.range.min(220.0),
                damage: damage * 0.28,
                element,
                duration_ticks: if frame.evolution_unlocked { 48 } else { 30 },
                stagger: damage * 0.15,
            });
            if five_burn_stacks {
                let target = burn_target.expect("five-stack burst has a live target");
                let target_aim = (target.position - frame.position).normalized();
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::Explosion,
                    center: target.position,
                    aim,
                    radius: 58.0,
                    damage: damage * 1.4,
                    element,
                    duration_ticks: 1,
                    stagger: damage * 0.5,
                });
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::FlameCone,
                    center: target.position,
                    aim: if target_aim == Vec2::ZERO {
                        aim
                    } else {
                        target_aim
                    },
                    radius: 58.0,
                    damage: damage * 0.18,
                    element,
                    duration_ticks: 90,
                    stagger: damage * 0.1,
                });
                state.heat_permille = 1_000;
            }
        }
        WeaponAction::Beam => {
            let width = spec.radius * if frame.evolution_unlocked { 2.0 } else { 1.0 };
            let end = frame.position + aim * spec.range;
            let _ = out.push(WeaponEvent::Beam {
                weapon: spec.id,
                owner: frame.owner,
                start: frame.position,
                end,
                width,
                damage,
                element,
                penetration: 255,
            });
            if frame.evolution_unlocked {
                let perpendicular = Vec2::new(-aim.y, aim.x);
                for side in [-1.0_f32, 1.0] {
                    let offset = perpendicular * (width * 1.6 * side);
                    let _ = out.push(WeaponEvent::Beam {
                        weapon: spec.id,
                        owner: frame.owner,
                        start: frame.position + offset,
                        end: end + offset,
                        width: width * 0.5,
                        damage: damage * 0.44,
                        element,
                        penetration: 255,
                    });
                }
            }
        }
        WeaponAction::HomingMissile => {
            let target = primary_target(frame)
                .map_or(frame.position + aim * spec.range, |target| {
                    target.position + target.velocity * 0.18
                });
            let direction = (target - frame.position).normalized();
            let missile_count: u8 = if frame.evolution_unlocked { 2 } else { 1 };
            for missile in 0..missile_count {
                let side = if missile == 0 { -1.0 } else { 1.0 };
                let offset = Vec2::new(-direction.y, direction.x) * (side * 7.0);
                let _ = out.push(WeaponEvent::Projectile {
                    weapon: spec.id,
                    owner: frame.owner,
                    position: frame.position + offset,
                    velocity: direction * spec.projectile_speed,
                    homing_target: Some(target),
                    radius: spec.radius,
                    damage: damage / f64::from(missile_count),
                    element,
                    penetration: 0,
                    wall_bounces: Some(0),
                    homing_turn_permille: 500,
                    lifespan_ticks: Some(240),
                    ricochet_split_every: 0,
                    ricochet_child_damage_permille: 0,
                    momentum_refraction: false,
                    impact_cluster: frame.evolution_unlocked,
                    lightning_on_kill: false,
                });
            }
            if frame.evolution_unlocked {
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::Explosion,
                    center: target,
                    aim: direction,
                    radius: 42.0,
                    damage: damage * 0.28,
                    element,
                    duration_ticks: 1,
                    stagger: damage * 0.35,
                });
            }
        }
        WeaponAction::OrbitDrones => {
            state.orbit_phase = state.orbit_phase.wrapping_add(1);
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::OrbitDrones,
                start: frame.position,
                end: frame.position + aim * spec.range.min(170.0),
                // The patrol ring is an escort envelope around the ship. A
                // 34px field was too small to protect the formation or touch
                // enemies at the weapon's authored 130px engagement range.
                radius: spec.range.min(90.0),
                duration_ticks: 48,
                magnitude_permille: if frame.evolution_unlocked {
                    8_000
                } else {
                    4_000
                },
                element,
            });
            let drones: u8 = if frame.evolution_unlocked { 8 } else { 4 };
            for drone in 0..drones {
                let phase = drone as f32 / f32::from(drones);
                let radial = Vec2::new(1.0 - phase * 2.0, (phase - 0.5) * 1.2).normalized();
                let _ = out.push(WeaponEvent::Projectile {
                    weapon: spec.id,
                    owner: frame.owner,
                    position: frame.position + radial * 44.0,
                    velocity: aim * spec.projectile_speed,
                    homing_target: primary_target(frame).map(|target| target.position),
                    radius: 5.0,
                    // Drones are the weapon's primary damage source. The old
                    // 18% dart left the escort weapon with less than one base
                    // hit per activation after four projectiles were split.
                    damage: damage * 0.36,
                    element,
                    penetration: 1,
                    wall_bounces: Some(0),
                    homing_turn_permille: 260,
                    lifespan_ticks: Some(150),
                    ricochet_split_every: 0,
                    ricochet_child_damage_permille: 0,
                    momentum_refraction: false,
                    impact_cluster: false,
                    lightning_on_kill: false,
                });
            }
        }
        WeaponAction::VanguardStrike => {
            if let Some(target) = primary_target(frame) {
                let direction =
                    (target.position + target.velocity * 0.12 - frame.position).normalized();
                let _ = out.push(WeaponEvent::Projectile {
                    weapon: spec.id,
                    owner: frame.owner,
                    position: frame.position,
                    velocity: direction * spec.projectile_speed,
                    homing_target: Some(target.position + target.velocity * 0.12),
                    radius: spec.radius,
                    damage: damage * if target.rank >= 2 { 1.3 } else { 1.0 },
                    element,
                    penetration: 0,
                    wall_bounces: Some(0),
                    homing_turn_permille: 460,
                    lifespan_ticks: Some(120),
                    ricochet_split_every: 0,
                    ricochet_child_damage_permille: 0,
                    momentum_refraction: false,
                    impact_cluster: false,
                    lightning_on_kill: frame.evolution_unlocked,
                });
                if frame.evolution_unlocked {
                    let _ = out.push(WeaponEvent::Area {
                        weapon: spec.id,
                        owner: frame.owner,
                        kind: AreaKind::Shockwave,
                        center: target.position,
                        aim: direction,
                        radius: 44.0,
                        damage: damage * 0.35,
                        element,
                        duration_ticks: 1,
                        stagger: damage,
                    });
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use starsweep_content::{weapon_spec, WeaponId};

    use super::{emit, AreaKind, WeaponEmission, WeaponEvent, WeaponFrame, WeaponState};
    use crate::{Vec2, WeaponTarget};

    #[test]
    fn quantum_marble_children_stay_low_damage_and_keep_eternal_ricochets() {
        let output = super::super::tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W01Ricochet,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        let projectile = output.iter().find_map(|event| match event {
            WeaponEvent::Projectile {
                damage,
                wall_bounces,
                lifespan_ticks,
                ricochet_split_every,
                ricochet_child_damage_permille,
                ..
            } => Some((
                damage,
                wall_bounces,
                lifespan_ticks,
                ricochet_split_every,
                ricochet_child_damage_permille,
            )),
            _ => None,
        });
        assert_eq!(
            projectile,
            Some((12.0, None, None, 6, 80)),
            "evolution adds six-bounce micro-balls without limiting parent lifetime or ricochets"
        );
    }

    fn flame_burst_count(state: &mut WeaponState, stacks: u8) -> usize {
        let mut targets = [None; crate::MAX_WEAPON_TARGETS];
        targets[0] = Some(WeaponTarget {
            position: Vec2::new(220.0, 300.0),
            hit_points: 1_000.0,
            flags: u16::from(stacks) << 3,
            ..WeaponTarget::default()
        });
        let mut output = WeaponEmission::default();
        emit(
            *weapon_spec(WeaponId::W02Flame),
            WeaponFrame {
                weapon: WeaponId::W02Flame,
                targets,
                target_count: 1,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
            100.0,
            state,
            &mut output,
        );
        output
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    WeaponEvent::Area {
                        kind: AreaKind::Explosion,
                        ..
                    }
                )
            })
            .count()
    }

    #[test]
    fn evolved_flame_burst_requires_a_fresh_five_stack_threshold() {
        let mut state = WeaponState::default();
        assert_eq!(flame_burst_count(&mut state, 4), 0);
        assert_eq!(flame_burst_count(&mut state, 5), 1);
        assert_eq!(flame_burst_count(&mut state, 5), 0);
        assert_eq!(flame_burst_count(&mut state, 4), 0);
        assert_eq!(flame_burst_count(&mut state, 5), 1);
    }
}
