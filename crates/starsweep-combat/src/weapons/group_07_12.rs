use starsweep_content::WeaponAction;

use super::{
    element_for, normalized_aim, primary_target, AreaKind, FieldKind, FusionId, WeaponEmission,
    WeaponEvent, WeaponFrame, WeaponState, WEAPON_RATE_CADENCE_BASIS_POINTS, WEAPON_RATE_MAX,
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
            // Put the gate just in front of the firing ship. Placing it at a
            // fraction of the long authored range can put it beyond a nearby
            // target, so allied shots hit the target before ever crossing the
            // support field (and the evolved second gate then never triggers).
            let center = frame.position + aim * (spec.radius * 0.7);
            let gate_spacing = spec.radius * 0.4;
            let across_fire_lane = Vec2::new(-aim.y, aim.x);
            let duration = weapon_cooldown_ticks(spec.cooldown_ticks, frame);
            // Keep the corridor broad and constant so upgrading the strength
            // does not make a firing lane appear or disappear at a threshold.
            let gate_radius = 22.0;
            // Strength rises with the rate track so every grade improves
            // allied shots that cross the gate. Keep the progression modest
            // because it applies across the whole squad. The W1 prism fusion
            // retains its authored full-strength reset gate.
            let rate = u32::from(frame.rate_level.clamp(1, WEAPON_RATE_MAX) - 1);
            let gate_strength = if frame.fusion == Some(FusionId::EternalPrismArray) {
                1_520
            } else {
                (1_050 + rate * 3) as u16
            };
            for gate in 0..if frame.evolution_unlocked { 2 } else { 1 } {
                let offset = if frame.evolution_unlocked && gate == 0 {
                    -aim * gate_spacing
                } else if frame.evolution_unlocked {
                    aim * gate_spacing
                } else {
                    Vec2::ZERO
                };
                let gate_center = center + offset;
                let gate_half_width = across_fire_lane * half_length;
                let _ = out.push(WeaponEvent::Field {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: FieldKind::BoostLine,
                    start: gate_center - gate_half_width,
                    end: gate_center + gate_half_width,
                    // A stable corridor lets strength upgrades improve the
                    // same cohort of allied shots at every rate grade.
                    radius: gate_radius,
                    duration_ticks: duration,
                    // Stronger rate grades improve the boost delivered to
                    // every allied shot that crosses the gate. The support
                    // multiplier intentionally depends on rate only, so power
                    // upgrades do not compound across every squad projectile.
                    magnitude_permille: gate_strength,
                    element,
                });
            }
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::Shockwave,
                center: primary_target(frame).map_or(center, |target| target.position),
                aim,
                radius: spec.radius.min(225.0),
                damage: damage * 0.3,
                element,
                duration_ticks: 1,
                stagger: damage * 0.2,
            });
        }
        WeaponAction::SawOrbit => {
            // Orbit in simulation time rather than per activation. This keeps
            // the saw's path independent of weapon cooldown, so a rate grade
            // samples the same path more often instead of aliasing a target
            // out of its overlap window. Overdrive spins the orbit faster.
            let cycle_ticks = u64::from(spec.cooldown_ticks.max(1));
            let phase_units = if frame.overdrive { 12_u64 } else { 7_u64 };
            let phase = ((frame.tick / cycle_ticks % 256) * phase_units
                + (frame.tick % cycle_ticks) * phase_units / cycle_ticks)
                as u8;
            state.orbit_phase = phase;
            let saw_count: u8 = if frame.evolution_unlocked { 3 } else { 1 };
            let rate = u32::from(frame.rate_level.clamp(1, WEAPON_RATE_MAX) - 1);
            let coverage_permille = if frame.evolution_unlocked {
                1_600
            } else {
                1_000 + (rate * 28).min(1_000)
            };
            let saw_radius = spec.radius * coverage_permille as f32 / 1_000.0;
            let orbit_phase = f32::from(state.orbit_phase) * core::f32::consts::TAU / 256.0;
            for saw in 0..saw_count {
                let phase =
                    orbit_phase + core::f32::consts::TAU * f32::from(saw) / f32::from(saw_count);
                let orbit = Vec2::new(phase.sin(), -phase.cos());
                let center = frame.position + orbit * spec.range.min(90.0);
                let _ = out.push(WeaponEvent::Area {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: AreaKind::SawArc,
                    center,
                    aim: normalized_orbit(orbit),
                    radius: saw_radius,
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
                        homing_target: Some(frame.position),
                        radius: 7.0,
                        damage: damage * 0.45,
                        element,
                        penetration: 1,
                        wall_bounces: Some(0),
                        homing_turn_permille: 260,
                        lifespan_ticks: Some(180),
                        ricochet_split_every: 0,
                        ricochet_child_damage_permille: 0,
                        momentum_refraction: false,
                        impact_cluster: false,
                        lightning_on_kill: false,
                    });
                }
            }
            if let Some(target) = primary_target(frame) {
                let target_aim = (target.position - frame.position).normalized();
                if target_aim != Vec2::ZERO {
                    // The orbit remains the weapon's area-control identity;
                    // its leading blade also makes one target-locked cut per
                    // activation so cadence upgrades cannot lose DPS when an
                    // orbit sample lands on a less favorable angle.
                    let _ = out.push(WeaponEvent::Area {
                        weapon: spec.id,
                        owner: frame.owner,
                        kind: AreaKind::SawArc,
                        center: target.position,
                        aim: -target_aim,
                        radius: spec.radius * 0.5,
                        damage,
                        element,
                        duration_ticks: 1,
                        stagger: damage * 0.3,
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
            let pool_radius = if frame.evolution_unlocked {
                (spec.radius * 1.35).min(180.0)
            } else {
                spec.radius.min(180.0)
            };
            let pool_duration = if frame.evolution_unlocked { 240 } else { 180 };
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
                momentum_refraction: false,
                impact_cluster: false,
                lightning_on_kill: false,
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
                duration_ticks: pool_duration,
                stagger: damage * 0.4,
            });
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::Bubble,
                start: target,
                end: target,
                radius: pool_radius,
                duration_ticks: pool_duration,
                magnitude_permille: 700,
                element,
            });
        }
        WeaponAction::TimeField => {
            let target = primary_target(frame).map_or(frame.position + aim * 120.0, |t| t.position);
            let dome_radius = if frame.evolution_unlocked {
                180.0
            } else {
                spec.radius.min(180.0)
            };
            // Avoid overlapping evolved capture windows at the level-cap
            // cooldown (about 209 ticks). Overlap echoed the same allied fire
            // from multiple active domes and inflated this control weapon's
            // squad contribution. Its upgrade still gains area, slow strength,
            // and the authored 35% expiry shatter.
            let duration_ticks = if frame.evolution_unlocked {
                weapon_cooldown_ticks(spec.cooldown_ticks, frame).min(150)
            } else {
                180
            };
            // The evolved field's 150-permille magnitude is a runtime contract:
            // SimWorld accumulates damage dealt under this dome and releases it
            // as a shatter burst when its bounded capture window expires.
            // The dome also deals a low, steady cryo pulse so this control
            // weapon contributes real combat damage while its slow is active.
            let _ = out.push(WeaponEvent::Area {
                weapon: spec.id,
                owner: frame.owner,
                kind: AreaKind::TimeDome,
                center: target,
                aim,
                radius: dome_radius,
                damage: damage * 0.6,
                element,
                duration_ticks,
                stagger: damage * 0.25,
            });
            let _ = out.push(WeaponEvent::Field {
                weapon: spec.id,
                owner: frame.owner,
                kind: FieldKind::TimeSlow,
                start: target,
                end: target,
                radius: dome_radius,
                duration_ticks,
                magnitude_permille: if frame.evolution_unlocked { 150 } else { 400 },
                element,
            });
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
                momentum_refraction: false,
                impact_cluster: false,
                lightning_on_kill: false,
            });
            let bubble_duration = if frame.evolution_unlocked { 180 } else { 120 };
            // A 1,500-permille evolved bubble is a member of the linked crystal
            // matrix. SimWorld consumes the owner's linked bubbles on the first
            // pop and detonates each center once.
            let bubble_count = if frame.evolution_unlocked { 2 } else { 1 };
            let bubble_spacing = Vec2::new(-aim.y, aim.x) * (spec.radius * 0.5);
            for bubble in 0..bubble_count {
                let offset = if bubble == 0 {
                    Vec2::ZERO
                } else {
                    bubble_spacing
                };
                let center = target + offset;
                let _ = out.push(WeaponEvent::Field {
                    weapon: spec.id,
                    owner: frame.owner,
                    kind: FieldKind::Bubble,
                    start: center,
                    end: center,
                    radius: spec.radius.min(180.0),
                    duration_ticks: bubble_duration,
                    magnitude_permille: if frame.evolution_unlocked { 1_500 } else { 750 },
                    element,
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

fn weapon_cooldown_ticks(base_ticks: u16, frame: WeaponFrame) -> u16 {
    let rate = u32::from(frame.rate_level.clamp(1, WEAPON_RATE_MAX) - 1);
    let cadence_bonus = u32::from(WEAPON_RATE_CADENCE_BASIS_POINTS) * rate / 10;
    let rate_bonus = u32::from(frame.rate_buff_permille.clamp(500, 4_000)).saturating_sub(1_000);
    let rate_permille = (1_000 + cadence_bonus + rate_bonus).min(4_000);
    let cooldown = u32::from(base_ticks) * 1_000 / rate_permille.max(1);
    let cooldown = cooldown.min(u32::from(u16::MAX - 1)) as u16 + 1;
    if frame.overdrive {
        (u32::from(cooldown) * 2 / 3).max(1) as u16
    } else {
        cooldown
    }
}

#[cfg(test)]
mod tests {
    use super::super::tick_weapon;
    use super::{
        emit, weapon_cooldown_ticks, AreaKind, FieldKind, FusionId, WeaponEmission, WeaponEvent,
        WeaponFrame, WeaponState,
    };
    use crate::Vec2;
    use starsweep_content::{weapon_spec, WeaponId};

    #[test]
    fn evolved_inferno_tower_accumulates_shared_heat_across_three_targets() {
        let frame = WeaponFrame {
            weapon: WeaponId::W11Inferno,
            position: Vec2::new(225.0, 700.0),
            target_count: 3,
            targets: [
                Some(super::super::WeaponTarget {
                    position: Vec2::new(140.0, 240.0),
                    ..super::super::WeaponTarget::default()
                }),
                Some(super::super::WeaponTarget {
                    position: Vec2::new(225.0, 220.0),
                    ..super::super::WeaponTarget::default()
                }),
                Some(super::super::WeaponTarget {
                    position: Vec2::new(310.0, 240.0),
                    ..super::super::WeaponTarget::default()
                }),
                None,
                None,
                None,
                None,
                None,
            ],
            evolution_unlocked: true,
            ..WeaponFrame::default()
        };
        let mut state = WeaponState::default();
        let mut prior_heat = 0;
        let mut prior_beam_damage = 0.0;

        for _ in 0..3 {
            let mut output = WeaponEmission::default();
            emit(
                *weapon_spec(WeaponId::W11Inferno),
                frame,
                100.0,
                &mut state,
                &mut output,
            );

            assert_eq!(state.heat_permille, prior_heat + 120);
            let beam_damage = output
                .iter()
                .filter_map(|event| match event {
                    WeaponEvent::Beam { damage, .. } => Some(damage),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(beam_damage.len(), 3);
            assert!(beam_damage.iter().all(|damage| *damage > prior_beam_damage));
            prior_heat = state.heat_permille;
            prior_beam_damage = beam_damage[0];
        }
    }

    #[test]
    fn evolved_saws_rotate_and_throw_homing_return_blades() {
        let frame = WeaponFrame {
            weapon: WeaponId::W08Saw,
            position: Vec2::new(225.0, 650.0),
            rate_level: 36,
            overdrive: true,
            evolution_unlocked: true,
            ..WeaponFrame::default()
        };
        let mut state = WeaponState::default();
        let mut first_centers = [Vec2::ZERO; 3];
        for activation in 0..3 {
            state.cooldown_ticks = 0;
            let frame = WeaponFrame {
                tick: activation as u64 * 18,
                ..frame
            };
            let output = tick_weapon(&mut state, frame).unwrap();
            let centers = output
                .iter()
                .filter_map(|event| match event {
                    WeaponEvent::Area {
                        kind: AreaKind::SawArc,
                        center,
                        ..
                    } => Some(center),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(centers.len(), 3);
            if activation == 0 {
                first_centers.copy_from_slice(&centers);
            }
            if activation == 1 {
                assert!(first_centers
                    .iter()
                    .zip(&centers)
                    .all(|(previous, current)| (*previous - *current).length() > 1.0));
            }
            if activation == 2 {
                let blade = output.iter().find_map(|event| match event {
                    WeaponEvent::Projectile {
                        homing_target,
                        wall_bounces,
                        homing_turn_permille,
                        lifespan_ticks,
                        ..
                    } => Some((
                        homing_target,
                        wall_bounces,
                        homing_turn_permille,
                        lifespan_ticks,
                    )),
                    _ => None,
                });
                assert_eq!(blade, Some((Some(frame.position), Some(0), 260, Some(180))));
            }
        }
        assert!(state.orbit_phase > 0);
    }

    #[test]
    fn saw_rate_increases_coverage_without_skipping_orbit_positions() {
        let spec = *weapon_spec(WeaponId::W08Saw);
        let mut previous_radius = 0.0;
        for rate_level in 1..=36 {
            let frame = WeaponFrame {
                weapon: WeaponId::W08Saw,
                rate_level,
                ..WeaponFrame::default()
            };
            let mut state = WeaponState::default();
            let output = tick_weapon(&mut state, frame).unwrap();
            let radius = output
                .iter()
                .find_map(|event| match event {
                    WeaponEvent::Area {
                        kind: AreaKind::SawArc,
                        radius,
                        ..
                    } => Some(radius),
                    _ => None,
                })
                .expect("saw activation emits a damaging arc");
            assert!(radius >= previous_radius);
            assert!(radius <= spec.radius * 2.0);
            previous_radius = radius;
        }

        for tick in [0, 53, 117] {
            let one = tick_weapon(
                &mut WeaponState::default(),
                WeaponFrame {
                    tick,
                    weapon: WeaponId::W08Saw,
                    rate_level: 1,
                    ..WeaponFrame::default()
                },
            )
            .unwrap();
            let two = tick_weapon(
                &mut WeaponState::default(),
                WeaponFrame {
                    tick,
                    weapon: WeaponId::W08Saw,
                    rate_level: 2,
                    ..WeaponFrame::default()
                },
            )
            .unwrap();
            let first_center = one.iter().find_map(|event| match event {
                WeaponEvent::Area {
                    kind: AreaKind::SawArc,
                    center,
                    ..
                } => Some(center),
                _ => None,
            });
            let second_center = two.iter().find_map(|event| match event {
                WeaponEvent::Area {
                    kind: AreaKind::SawArc,
                    center,
                    ..
                } => Some(center),
                _ => None,
            });
            assert_eq!(first_center, second_center);
        }
    }

    #[test]
    fn saw_orbit_keeps_a_target_locked_leading_cut_when_a_target_is_visible() {
        let target = super::super::WeaponTarget {
            position: Vec2::new(225.0, 320.0),
            hit_points: 1_000.0,
            ..super::super::WeaponTarget::default()
        };
        let output = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W08Saw,
                position: Vec2::new(225.0, 410.0),
                targets: [Some(target), None, None, None, None, None, None, None],
                target_count: 1,
                ..WeaponFrame::default()
            },
        )
        .unwrap();

        assert!(output.iter().any(|event| matches!(
            event,
            WeaponEvent::Area {
                kind: AreaKind::SawArc,
                center,
                duration_ticks: 1,
                damage,
                ..
            } if center == target.position && damage > 0.0
        )));
    }

    #[test]
    fn boost_line_rate_improves_cadence_and_allied_shot_amplification() {
        let mut previous_cooldown = u16::MAX;
        let mut previous_strength = 0;
        for rate_level in 1..=36 {
            let frame = WeaponFrame {
                weapon: WeaponId::W07BoostLine,
                rate_level,
                ..WeaponFrame::default()
            };
            let output = tick_weapon(&mut WeaponState::default(), frame).unwrap();
            let (radius, strength) = output
                .iter()
                .find_map(|event| match event {
                    WeaponEvent::Field {
                        kind: FieldKind::BoostLine,
                        radius,
                        magnitude_permille,
                        ..
                    } => Some((radius, magnitude_permille)),
                    _ => None,
                })
                .expect("boost activation emits a crossing corridor");
            let cooldown =
                weapon_cooldown_ticks(weapon_spec(WeaponId::W07BoostLine).cooldown_ticks, frame);
            assert!((radius - 22.0).abs() < f32::EPSILON);
            assert!(strength >= previous_strength);
            assert!(strength <= 4_000);
            assert!(cooldown <= previous_cooldown);
            if rate_level == 36 {
                assert!(cooldown < weapon_spec(WeaponId::W07BoostLine).cooldown_ticks);
            }
            previous_cooldown = cooldown;
            previous_strength = strength;
        }

        let high_power = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W07BoostLine,
                power_level: 2_700,
                rate_level: 36,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        let high_power_strength = high_power
            .iter()
            .find_map(|event| match event {
                WeaponEvent::Field {
                    kind: FieldKind::BoostLine,
                    magnitude_permille,
                    ..
                } => Some(magnitude_permille),
                _ => None,
            })
            .expect("high power still emits the rate-scaled support gate");
        assert_eq!(high_power_strength, 1_155);
    }

    #[test]
    fn evolved_boost_gates_span_the_fire_lane_and_are_separated_along_it() {
        let output = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W07BoostLine,
                position: Vec2::new(225.0, 700.0),
                aim: Vec2::new(0.0, -1.0),
                rate_level: 36,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        let gates = output
            .iter()
            .filter_map(|event| match event {
                WeaponEvent::Field {
                    kind: FieldKind::BoostLine,
                    start,
                    end,
                    ..
                } => Some((start, end)),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(gates.len(), 2);
        assert!(gates.iter().all(|(start, end)| {
            (start.y - end.y).abs() < f32::EPSILON && (start.x - end.x).abs() >= 600.0
        }));
        assert!((gates[0].0.y - gates[1].0.y).abs() >= 20.0);
        // Both gates must sit before a nearby target, where player and allied
        // shots cross them before impact. A long-range-centered gate can land
        // behind the target and silently remove the support/evolution payoff.
        assert!(gates.iter().all(|(start, end)| {
            let center = (*start + *end) * 0.5;
            let distance_ahead = (center - Vec2::new(225.0, 700.0)).dot(Vec2::new(0.0, -1.0));
            // The fixed 80 px test target has a 42 px collision radius, so
            // each field must be reached before its leading contact edge.
            (0.0..38.0).contains(&distance_ahead)
        }));
    }

    #[test]
    fn ricochet_fusion_keeps_a_full_strength_w1_refresh_gate() {
        let output = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W07BoostLine,
                rate_level: 36,
                evolution_unlocked: true,
                fusion: Some(FusionId::EternalPrismArray),
                fusion_partner: Some(WeaponId::W01Ricochet),
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        let strengths: Vec<_> = output
            .iter()
            .filter_map(|event| match event {
                WeaponEvent::Field {
                    kind: FieldKind::BoostLine,
                    magnitude_permille,
                    ..
                } => Some(magnitude_permille),
                _ => None,
            })
            .collect();
        assert_eq!(strengths, [1_520, 1_520]);
    }

    #[test]
    fn boost_gate_duration_tracks_the_weapon_cooldown() {
        let frame = WeaponFrame {
            weapon: WeaponId::W07BoostLine,
            rate_level: 36,
            rate_buff_permille: 1_250,
            overdrive: true,
            evolution_unlocked: true,
            ..WeaponFrame::default()
        };
        let mut state = WeaponState::default();
        let output = tick_weapon(&mut state, frame).unwrap();
        let duration = output.iter().find_map(|event| match event {
            WeaponEvent::Field {
                kind: FieldKind::BoostLine,
                duration_ticks,
                ..
            } => Some(duration_ticks),
            _ => None,
        });
        assert_eq!(duration, Some(state.cooldown_ticks));
        assert_eq!(state.cooldown_ticks, weapon_cooldown_ticks(240, frame));
    }

    #[test]
    fn acid_evolution_emits_a_larger_longer_persistent_pool_without_a_cast_explosion() {
        let output = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W09Acid,
                position: Vec2::new(225.0, 700.0),
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        let pool = output.iter().find_map(|event| match event {
            WeaponEvent::Area {
                kind: AreaKind::AcidPool,
                radius,
                duration_ticks,
                ..
            } => Some((radius, duration_ticks)),
            _ => None,
        });
        assert_eq!(pool, Some((91.8, 240)));
        assert!(!output.iter().any(|event| matches!(
            event,
            WeaponEvent::Area {
                kind: AreaKind::Explosion,
                ..
            }
        )));
    }

    #[test]
    fn base_time_dome_preserves_the_sixty_percent_hostile_projectile_slow() {
        let output = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W10TimeField,
                evolution_unlocked: false,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        assert!(output.iter().any(|event| matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W10TimeField,
                kind: FieldKind::TimeSlow,
                radius: 150.0,
                duration_ticks: 180,
                magnitude_permille: 400,
                ..
            }
        )));
    }

    #[test]
    fn evolved_time_dome_waits_for_runtime_expiry_instead_of_detonating_on_cast() {
        let owner = 3;
        let position = Vec2::new(225.0, 650.0);
        let center = Vec2::new(225.0, 530.0);
        let output = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W10TimeField,
                owner,
                position,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        assert!(output.iter().any(|event| matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W10TimeField,
                owner: field_owner,
                kind: FieldKind::TimeSlow,
                start,
                end,
                radius: 180.0,
                duration_ticks: 150,
                magnitude_permille: 150,
                ..
            } if field_owner == owner && start == center && end == center
        )));
        assert!(!output.iter().any(|event| matches!(
            event,
            WeaponEvent::Area {
                kind: AreaKind::Explosion,
                ..
            }
        )));
        assert!(output.iter().any(|event| matches!(
            event,
            WeaponEvent::Area {
                kind: AreaKind::TimeDome,
                damage,
                duration_ticks: 150,
                ..
            } if damage > 0.0
        )));
    }

    #[test]
    fn evolved_time_dome_capture_window_never_overlaps_its_next_cast() {
        for rate_level in 1..=36 {
            for overdrive in [false, true] {
                let frame = WeaponFrame {
                    weapon: WeaponId::W10TimeField,
                    rate_level,
                    overdrive,
                    evolution_unlocked: true,
                    ..WeaponFrame::default()
                };
                let mut state = WeaponState::default();
                let output = tick_weapon(&mut state, frame).unwrap();
                let duration = output.iter().find_map(|event| match event {
                    WeaponEvent::Field {
                        weapon: WeaponId::W10TimeField,
                        kind: FieldKind::TimeSlow,
                        duration_ticks,
                        ..
                    } => Some(duration_ticks),
                    _ => None,
                });

                assert!(duration.is_some_and(|duration| duration <= state.cooldown_ticks));
                assert!(duration.is_some_and(|duration| duration <= 150));
            }
        }
    }

    #[test]
    fn bubble_trap_field_persists_without_a_preimpact_explosion() {
        let owner = 5;
        let position = Vec2::new(225.0, 650.0);
        let center = Vec2::new(225.0, 150.0);
        let output = tick_weapon(
            &mut WeaponState::default(),
            WeaponFrame {
                weapon: WeaponId::W12Bubble,
                owner,
                position,
                evolution_unlocked: true,
                ..WeaponFrame::default()
            },
        )
        .unwrap();
        let bubbles = output
            .iter()
            .filter_map(|event| match event {
                WeaponEvent::Field {
                    weapon: WeaponId::W12Bubble,
                    owner: field_owner,
                    kind: FieldKind::Bubble,
                    start,
                    end,
                    radius,
                    duration_ticks,
                    magnitude_permille,
                    ..
                } if field_owner == owner => {
                    Some((start, end, radius, duration_ticks, magnitude_permille))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(bubbles.len(), 2);
        assert_eq!(
            bubbles[0],
            (center, center, 54.0, 180, 1_500),
            "the evolved crystal matrix keeps one field on the aim point"
        );
        assert_eq!(bubbles[1].2, 54.0);
        assert_eq!(bubbles[1].3, 180);
        assert_eq!(bubbles[1].4, 1_500);
        assert!((bubbles[1].0 - center).length() <= 27.0);
        assert!(!output.iter().any(|event| matches!(
            event,
            WeaponEvent::Area {
                kind: AreaKind::Explosion,
                ..
            }
        )));
    }
}
