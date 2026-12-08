use starsweep_content::{WeaponAction, WeaponId, WeaponSpec};

use super::{
    element_for, normalized_aim, primary_target, AreaKind, FieldKind, WeaponEmission, WeaponEvent,
    WeaponFrame, WeaponState,
};
use crate::Vec2;

const MAX_EVOLUTION_DAMAGE_PERMILLE: u16 = 4_000;
const MAX_DAMAGE_FIELD_STRENGTH_PERMILLE: u16 = 2_000;

fn evolved_field_strength(
    base_strength: u16,
    spec: WeaponSpec,
    frame: WeaponFrame,
    maximum: u16,
) -> u16 {
    let base_strength = base_strength.min(maximum);
    if frame.evolution_unlocked {
        (u32::from(base_strength)
            * u32::from(
                spec.evolution
                    .damage_permille
                    .clamp(1, MAX_EVOLUTION_DAMAGE_PERMILLE),
            )
            / 1_000)
            .min(u32::from(maximum)) as u16
    } else {
        base_strength
    }
}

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
                    // The authored volley count is real attack throughput:
                    // each of the eight-to-twenty-four micro-missiles carries
                    // its own damage budget rather than dividing one shot's
                    // damage among more visual projectiles.
                    damage,
                    element,
                    penetration: 0,
                    wall_bounces: Some(0),
                    homing_turn_permille: 360,
                    lifespan_ticks: Some(180),
                    ricochet_split_every: 0,
                    ricochet_child_damage_permille: 0,
                    momentum_refraction: false,
                    impact_cluster: false,
                    lightning_on_kill: false,
                });
            }
            if frame.evolution_unlocked {
                let target_count = usize::from(frame.target_count).min(frame.targets.len());
                for index in 1..target_count {
                    let (Some(previous), Some(target)) =
                        (frame.targets[index - 1], frame.targets[index])
                    else {
                        continue;
                    };
                    let _ = out.push(WeaponEvent::Beam {
                        weapon: spec.id,
                        owner: frame.owner,
                        start: previous.position,
                        end: target.position,
                        width: 9.0,
                        damage: damage * 0.12,
                        element,
                        penetration: 1,
                    });
                }
                if target_count == 1 {
                    if let Some(target) = frame.targets[0] {
                        let _ = out.push(WeaponEvent::Beam {
                            weapon: spec.id,
                            owner: frame.owner,
                            start: frame.position,
                            end: target.position,
                            width: 9.0,
                            damage: damage * 0.12,
                            element,
                            penetration: 1,
                        });
                    }
                }
            }
        }
        WeaponAction::BlackHole => {
            let target = primary_target(frame).map_or(frame.position + aim * 210.0, |t| t.position);
            let radius = if frame.evolution_unlocked {
                180.0
            } else {
                spec.radius.min(180.0)
            };
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::BlackHole,
                start: target,
                end: target,
                radius,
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
                radius,
                damage: damage * 0.38,
                element,
                duration_ticks: 144,
                stagger: damage * 0.6,
            });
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
                magnitude_permille: evolved_field_strength(
                    if frame.evolution_unlocked {
                        1_500
                    } else {
                        1_000
                    },
                    spec,
                    frame,
                    MAX_DAMAGE_FIELD_STRENGTH_PERMILLE,
                ),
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
            let mut previous_target = None;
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
                if frame.evolution_unlocked {
                    if let Some(from) = previous_target {
                        let _ = out.push(WeaponEvent::Field {
                            weapon: spec.id,
                            owner: frame.owner,
                            kind: FieldKind::TeslaNet,
                            start: from,
                            end: target.position,
                            radius: 10.0,
                            duration_ticks: 180,
                            magnitude_permille: evolved_field_strength(
                                1_000,
                                spec,
                                frame,
                                MAX_DAMAGE_FIELD_STRENGTH_PERMILLE,
                            ),
                            element: Some(crate::Element::Volt),
                        });
                    }
                }
                previous = target.position;
                previous_target = Some(target.position);
            }
            if frame.evolution_unlocked && count > 2 {
                let first = frame.targets[0].map(|target| target.position);
                if let Some(first) = first {
                    let _ = out.push(WeaponEvent::Beam {
                        weapon: spec.id,
                        owner: frame.owner,
                        start: previous,
                        end: first,
                        width: spec.radius * 1.8,
                        damage: damage * 0.36,
                        element,
                        penetration: 1,
                    });
                }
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
            if frame.evolution_unlocked {
                let release_y = frame.position.y - spec.range.min(176.0);
                let _ = out.push(WeaponEvent::Beam {
                    weapon: spec.id,
                    owner: frame.owner,
                    start: Vec2::new(0.0, release_y),
                    end: Vec2::new(450.0, release_y),
                    width: spec.radius,
                    damage: charged_damage * 1.35,
                    element: Some(crate::Element::Radiant),
                    penetration: u8::MAX,
                });
            }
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
            if frame.evolution_unlocked {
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
            }
            if frame.evolution_unlocked {
                // Keep the irradiated ground effect distinct from the three
                // authored delayed shockwave stages below.
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::NuclearZone,
                    center: target,
                    aim,
                    radius,
                    damage: damage * 0.24,
                    element,
                    duration_ticks: 90,
                    stagger: damage * 0.55,
                });
                for (delay_ticks, radius_permille, damage_permille) in
                    [(18, 450, 350), (36, 670, 470), (54, 890, 590)]
                {
                    let _ = out.push(WeaponEvent::DelayedArea {
                        weapon: spec.id,
                        owner: frame.owner,
                        delay_ticks,
                        kind: AreaKind::Shockwave,
                        center: target,
                        aim,
                        radius: radius * radius_permille as f32 / 1_000.0,
                        damage: damage * f64::from(damage_permille) / 1_000.0,
                        element,
                        duration_ticks: 1,
                        stagger: damage * 0.55,
                    });
                }
            } else {
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::NuclearZone,
                    center: target,
                    aim,
                    radius,
                    damage: damage * 0.35,
                    element,
                    duration_ticks: 180,
                    stagger: damage * 0.55,
                });
            }
            if frame.evolution_unlocked {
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
            }
        }
        _ => {}
    }
    if spec.id == WeaponId::W18Nuke && !frame.evolution_unlocked {
        state.active_evolution = false;
    }
}

#[cfg(test)]
mod tests {
    use starsweep_content::{weapon_spec, WeaponId};

    use super::{emit, WeaponEmission, WeaponEvent, WeaponFrame, WeaponState};
    use crate::{AreaKind, FieldKind, Vec2};

    fn live_emission(weapon: WeaponId, frame: WeaponFrame) -> WeaponEmission {
        emission_with_damage(weapon, frame, 100.0)
    }

    fn emission_with_damage(weapon: WeaponId, frame: WeaponFrame, damage: f64) -> WeaponEmission {
        let mut state = WeaponState::default();
        let mut output = WeaponEmission::default();
        emit(
            *weapon_spec(weapon),
            WeaponFrame { weapon, ..frame },
            damage,
            &mut state,
            &mut output,
        );
        output
    }

    fn live_tick(weapon: WeaponId, frame: WeaponFrame) -> WeaponEmission {
        super::super::tick_weapon(&mut WeaponState::default(), WeaponFrame { weapon, ..frame })
            .expect("valid weapon frames emit a live attack")
    }

    fn assert_evolution_damage_multiplier(weapon: WeaponId, base: f64, evolved: f64) {
        let expected = f64::from(weapon_spec(weapon).evolution.damage_permille) / 1_000.0;
        let measured = evolved / base;
        assert!(
            (measured - expected).abs() < 1.0e-9,
            "{} evolution should scale emitted damage by {expected:.3}, got {measured:.3}",
            weapon.as_str()
        );
    }

    fn targets() -> [Option<super::super::WeaponTarget>; 8] {
        [
            Some(super::super::WeaponTarget {
                position: Vec2::new(120.0, 240.0),
                velocity: Vec2::ZERO,
                hit_points: 500.0,
                rank: 0,
                flags: 0,
            }),
            Some(super::super::WeaponTarget {
                position: Vec2::new(220.0, 250.0),
                velocity: Vec2::ZERO,
                hit_points: 700.0,
                rank: 1,
                flags: 0,
            }),
            Some(super::super::WeaponTarget {
                position: Vec2::new(310.0, 270.0),
                velocity: Vec2::ZERO,
                hit_points: 900.0,
                rank: 2,
                flags: 0,
            }),
            None,
            None,
            None,
            None,
            None,
        ]
    }

    #[test]
    fn evolved_swarm_missiles_chain_real_beams_across_observed_targets() {
        let output = live_emission(
            WeaponId::W13Swarm,
            WeaponFrame {
                targets: targets(),
                target_count: 3,
                rate_level: 26,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        assert_eq!(
            output
                .iter()
                .filter(|event| matches!(event, WeaponEvent::Projectile { .. }))
                .count(),
            24
        );
        let chain_beams = output
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    WeaponEvent::Beam {
                        weapon: WeaponId::W13Swarm,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(chain_beams, 2);
        assert!(!output.iter().any(|event| matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W13Swarm,
                kind: FieldKind::TeslaNet,
                ..
            }
        )));
    }

    #[test]
    fn every_authored_swarm_missile_carries_its_own_damage_budget() {
        let output = live_emission(WeaponId::W13Swarm, WeaponFrame::default());
        let missiles = output
            .iter()
            .filter_map(|event| match event {
                WeaponEvent::Projectile {
                    weapon: WeaponId::W13Swarm,
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(missiles.len(), 8);
        assert!(missiles
            .iter()
            .all(|damage| (*damage - 100.0).abs() < 1.0e-9));
    }

    #[test]
    fn evolved_black_hole_uses_a_broader_absorption_field_and_waits_for_collapse() {
        let output = live_emission(
            WeaponId::W14BlackHole,
            WeaponFrame {
                targets: targets(),
                target_count: 3,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        assert!(output.iter().any(|event| matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W14BlackHole,
                kind: FieldKind::BlackHole,
                radius: 180.0,
                duration_ticks: 144,
                magnitude_permille: 1_600,
                ..
            }
        )));
        assert!(output.iter().any(|event| matches!(
            event,
            WeaponEvent::Area {
                kind: AreaKind::Singularity,
                duration_ticks: 144,
                ..
            }
        )));
        assert!(!output.iter().any(|event| matches!(
            event,
            WeaponEvent::Area {
                kind: AreaKind::Shockwave,
                ..
            }
        )));
    }

    #[test]
    fn evolved_chain_lightning_closes_its_live_beam_network() {
        let target_positions = targets();
        let output = live_emission(
            WeaponId::W16ChainLightning,
            WeaponFrame {
                targets: target_positions,
                target_count: 3,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        let beams = output
            .iter()
            .filter_map(|event| match event {
                WeaponEvent::Beam { start, end, .. } => Some((start, end)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(beams.len(), 4);
        assert_eq!(
            beams[3],
            (
                target_positions[2].unwrap().position,
                target_positions[0].unwrap().position
            )
        );
        let network = output
            .iter()
            .filter_map(|event| match event {
                WeaponEvent::Field {
                    weapon: WeaponId::W16ChainLightning,
                    kind: FieldKind::TeslaNet,
                    start,
                    end,
                    radius,
                    duration_ticks,
                    magnitude_permille,
                    element,
                    ..
                } => Some((
                    start,
                    end,
                    radius,
                    duration_ticks,
                    magnitude_permille,
                    element,
                )),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(network.len(), 2);
        assert_eq!(network[0].0, target_positions[0].unwrap().position);
        assert_eq!(network[0].1, target_positions[1].unwrap().position);
        assert_eq!(network[1].0, target_positions[1].unwrap().position);
        assert_eq!(network[1].1, target_positions[2].unwrap().position);
        assert!(network
            .iter()
            .all(|(_, _, radius, duration, magnitude, element)| {
                *radius == 10.0
                    && *duration == 180
                    && *magnitude == 1_800
                    && *element == Some(crate::Element::Volt)
            }));
    }

    #[test]
    fn evolved_blade_releases_a_full_width_piercing_sword_wave() {
        let output = live_emission(
            WeaponId::W17Blade,
            WeaponFrame {
                position: Vec2::new(225.0, 700.0),
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        assert!(output.iter().any(|event| matches!(
            event,
            WeaponEvent::Beam {
                weapon: WeaponId::W17Blade,
                start: Vec2 { x: 0.0, .. },
                end: Vec2 { x: 450.0, .. },
                penetration: u8::MAX,
                ..
            }
        )));
    }

    #[test]
    fn nuclear_evolution_adds_sequential_pulses_and_radiation_without_triggering_a_fusion() {
        let base = live_emission(
            WeaponId::W18Nuke,
            WeaponFrame {
                targets: targets(),
                target_count: 3,
                ..WeaponFrame::default()
            },
        );
        let evolved = live_emission(
            WeaponId::W18Nuke,
            WeaponFrame {
                targets: targets(),
                target_count: 3,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        let immediate_area_count = |output: &WeaponEmission| {
            output
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        WeaponEvent::Area {
                            kind: AreaKind::NuclearZone,
                            ..
                        }
                    )
                })
                .count()
        };
        assert_eq!(immediate_area_count(&base), 1);
        assert_eq!(immediate_area_count(&evolved), 1);
        let pulses = evolved
            .iter()
            .filter_map(|event| match event {
                WeaponEvent::DelayedArea {
                    delay_ticks,
                    kind,
                    radius,
                    damage,
                    duration_ticks,
                    stagger,
                    ..
                } => Some((delay_ticks, kind, radius, damage, duration_ticks, stagger)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(pulses.len(), 3);
        assert_eq!(
            pulses.iter().map(|pulse| pulse.0).collect::<Vec<_>>(),
            [18, 36, 54]
        );
        assert!(pulses.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(pulses.iter().all(|pulse| pulse.1 == AreaKind::Shockwave));
        assert!(pulses.iter().all(|pulse| pulse.4 == 1));
        assert!(pulses.iter().all(|pulse| pulse.5 > 0.0));
        assert!(pulses
            .windows(2)
            .all(|pair| { pair[0].2 < pair[1].2 && pair[0].3 < pair[1].3 }));
        assert!(!base.iter().any(|event| matches!(
            event,
            WeaponEvent::Beam {
                weapon: WeaponId::W18Nuke,
                ..
            }
        )));
        assert!(evolved.iter().any(|event| matches!(
            event,
            WeaponEvent::Beam {
                weapon: WeaponId::W18Nuke,
                ..
            }
        )));
        assert!(!evolved
            .iter()
            .any(|event| matches!(event, WeaponEvent::Fusion { .. })));
    }

    #[test]
    fn evolved_swarm_uses_its_catalog_damage_multiplier_for_missiles_and_chain_beams() {
        let base = live_tick(
            WeaponId::W13Swarm,
            WeaponFrame {
                targets: targets(),
                target_count: 2,
                ..WeaponFrame::default()
            },
        );
        let evolved = live_tick(
            WeaponId::W13Swarm,
            WeaponFrame {
                targets: targets(),
                target_count: 2,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        let missile_damage = |output: &WeaponEmission| {
            output.iter().find_map(|event| match event {
                WeaponEvent::Projectile {
                    weapon: WeaponId::W13Swarm,
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
        };
        let chain_beam_damage = |output: &WeaponEmission| {
            output.iter().find_map(|event| match event {
                WeaponEvent::Beam {
                    weapon: WeaponId::W13Swarm,
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
        };

        let base_missile = missile_damage(&base).expect("base swarm emits missiles");
        let evolved_missile = missile_damage(&evolved).expect("evolved swarm emits missiles");
        assert_evolution_damage_multiplier(WeaponId::W13Swarm, base_missile, evolved_missile);
        assert!((base_missile - 50.0).abs() < 1.0e-9);
        assert!((chain_beam_damage(&evolved).unwrap() - evolved_missile * 0.12).abs() < 1.0e-9);
    }

    #[test]
    fn evolved_black_hole_scales_its_singularity_damage_and_keeps_its_field_contract() {
        let base = live_tick(WeaponId::W14BlackHole, WeaponFrame::default());
        let evolved = live_tick(
            WeaponId::W14BlackHole,
            WeaponFrame {
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        let singularity_damage = |output: &WeaponEmission| {
            output.iter().find_map(|event| match event {
                WeaponEvent::Area {
                    kind: AreaKind::Singularity,
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
        };

        let base_damage = singularity_damage(&base).expect("base black hole pulses");
        let evolved_damage = singularity_damage(&evolved).expect("evolved black hole pulses");
        assert_evolution_damage_multiplier(WeaponId::W14BlackHole, base_damage, evolved_damage);
        assert!(evolved.iter().any(|event| matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W14BlackHole,
                kind: FieldKind::BlackHole,
                magnitude_permille: 1_600,
                ..
            }
        )));
    }

    #[test]
    fn evolved_holy_ward_scales_damage_and_respects_the_field_strength_cap() {
        let base = live_tick(WeaponId::W15HolyWard, WeaponFrame::default());
        let evolved = live_tick(
            WeaponId::W15HolyWard,
            WeaponFrame {
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        let shield_damage = |output: &WeaponEmission| {
            output.iter().find_map(|event| match event {
                WeaponEvent::Shield {
                    weapon: WeaponId::W15HolyWard,
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
        };

        let base_damage = shield_damage(&base).expect("base ward emits its pulse");
        let evolved_damage = shield_damage(&evolved).expect("evolved ward emits its pulse");
        assert_evolution_damage_multiplier(WeaponId::W15HolyWard, base_damage, evolved_damage);
        assert!(evolved.iter().any(|event| matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W15HolyWard,
                kind: FieldKind::HolyWard,
                magnitude_permille: 2_000,
                ..
            }
        )));
    }

    #[test]
    fn evolved_chain_lightning_scales_beams_and_tesla_field_strength() {
        let frame = WeaponFrame {
            targets: targets(),
            target_count: 3,
            ..WeaponFrame::default()
        };
        let base = live_tick(WeaponId::W16ChainLightning, frame);
        let evolved = live_tick(
            WeaponId::W16ChainLightning,
            WeaponFrame {
                evolution_unlocked: true,
                ..frame
            },
        );
        let first_beam_damage = |output: &WeaponEmission| {
            output.iter().find_map(|event| match event {
                WeaponEvent::Beam {
                    weapon: WeaponId::W16ChainLightning,
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
        };

        let base_damage = first_beam_damage(&base).expect("base chain lightning emits a beam");
        let evolved_damage = first_beam_damage(&evolved).expect("evolved chain emits a beam");
        assert_evolution_damage_multiplier(
            WeaponId::W16ChainLightning,
            base_damage,
            evolved_damage,
        );
        assert!(evolved.iter().any(|event| matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W16ChainLightning,
                kind: FieldKind::TeslaNet,
                magnitude_permille: 1_800,
                ..
            }
        )));
    }

    #[test]
    fn evolved_nuclear_strike_scales_its_payload_before_the_sixty_five_percent_cap() {
        let mut high_health_targets = targets();
        high_health_targets[0]
            .as_mut()
            .expect("the first test target is present")
            .hit_points = 7_000.0;
        let base_frame = WeaponFrame {
            targets: high_health_targets,
            target_count: 1,
            ..WeaponFrame::default()
        };
        let base = live_tick(WeaponId::W18Nuke, base_frame);
        let evolved = live_tick(
            WeaponId::W18Nuke,
            WeaponFrame {
                evolution_unlocked: true,
                ..base_frame
            },
        );
        let nuke_damage = |output: &WeaponEmission| {
            output.iter().find_map(|event| match event {
                WeaponEvent::Nuke {
                    weapon: WeaponId::W18Nuke,
                    damage,
                    ..
                } => Some(damage),
                _ => None,
            })
        };

        assert_eq!(nuke_damage(&base), Some(2_500.0));
        // Evolution scales the base payload by the catalog's 2× multiplier
        // before the target-health execute cap reduces it to 65% of 7,000 HP.
        assert_eq!(nuke_damage(&evolved), Some(4_550.0));

        high_health_targets[0]
            .as_mut()
            .expect("the first test target is present")
            .hit_points = 20_000.0;
        let uncapped_evolved = live_tick(
            WeaponId::W18Nuke,
            WeaponFrame {
                targets: high_health_targets,
                target_count: 1,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        );
        assert_eq!(nuke_damage(&uncapped_evolved), Some(5_000.0));

        let mut low_health_targets = targets();
        low_health_targets[0]
            .as_mut()
            .expect("the first test target is present")
            .hit_points = 1_000.0;
        let capped = emission_with_damage(
            WeaponId::W18Nuke,
            WeaponFrame {
                targets: low_health_targets,
                target_count: 1,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
            5_000.0,
        );
        assert_eq!(nuke_damage(&capped), Some(650.0));
    }
}
