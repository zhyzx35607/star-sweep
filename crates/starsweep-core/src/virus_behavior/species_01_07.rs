use super::{AbilityKind, AbilityTrigger, ProjectilePattern, VirusAbilityProfile};
use starsweep_content::VirusId;

pub(super) const PROFILES: [VirusAbilityProfile; 7] = [
    VirusAbilityProfile {
        species: VirusId::Normal,
        kind: AbilityKind::ClusterResonance,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 180,
        telegraph_ticks: 18,
        active_ticks: 90,
        recovery_ticks: 18,
        radius: 150.0,
        projectile_speed: 90.0,
        damage: 1.0,
        projectile_count: 1,
        pulse_interval_ticks: 15,
        strength: 1.12,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Fast,
        kind: AbilityKind::TailwindDash,
        trigger: AbilityTrigger::PlayerNear,
        pattern: ProjectilePattern::Aimed,
        cooldown_ticks: 210,
        telegraph_ticks: 21,
        active_ticks: 24,
        recovery_ticks: 24,
        radius: 108.0,
        projectile_speed: 250.0,
        damage: 6.0,
        projectile_count: 2,
        pulse_interval_ticks: 24,
        strength: 1.30,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Mid,
        kind: AbilityKind::Shockwave,
        trigger: AbilityTrigger::PlayerNear,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 240,
        telegraph_ticks: 36,
        active_ticks: 48,
        recovery_ticks: 30,
        radius: 190.0,
        projectile_speed: 125.0,
        damage: 8.0,
        projectile_count: 8,
        pulse_interval_ticks: 48,
        strength: 1.25,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Slow,
        kind: AbilityKind::GravityWell,
        trigger: AbilityTrigger::PlayerNear,
        pattern: ProjectilePattern::DelayedArc,
        cooldown_ticks: 330,
        telegraph_ticks: 42,
        active_ticks: 180,
        recovery_ticks: 36,
        radius: 165.0,
        projectile_speed: 95.0,
        damage: 4.0,
        projectile_count: 1,
        pulse_interval_ticks: 45,
        strength: 0.58,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Tadpole,
        kind: AbilityKind::LarvaHatch,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Aimed,
        cooldown_ticks: 420,
        telegraph_ticks: 30,
        active_ticks: 6,
        recovery_ticks: 42,
        radius: 220.0,
        projectile_speed: 180.0,
        damage: 2.5,
        projectile_count: 4,
        pulse_interval_ticks: 6,
        strength: 1.40,
        summon_cap: 5,
    },
    VirusAbilityProfile {
        species: VirusId::Fan,
        kind: AbilityKind::TwinArc,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Fan,
        cooldown_ticks: 270,
        telegraph_ticks: 60,
        active_ticks: 90,
        recovery_ticks: 48,
        radius: 230.0,
        projectile_speed: 235.0,
        damage: 5.5,
        projectile_count: 8,
        pulse_interval_ticks: 45,
        strength: 1.15,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Spore,
        kind: AbilityKind::SporeCloud,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::DelayedArc,
        cooldown_ticks: 360,
        telegraph_ticks: 24,
        active_ticks: 150,
        recovery_ticks: 54,
        radius: 135.0,
        projectile_speed: 80.0,
        damage: 3.5,
        projectile_count: 3,
        pulse_interval_ticks: 30,
        strength: 0.80,
        summon_cap: 0,
    },
];

#[cfg(test)]
mod tests {
    use super::{AbilityKind, AbilityTrigger, ProjectilePattern, VirusAbilityProfile, PROFILES};
    use crate::TICK_HZ;
    use starsweep_content::VirusId;

    fn milliseconds(ticks: u16) -> u32 {
        u32::from(ticks) * 1_000 / TICK_HZ
    }

    fn assert_profiles_are_bounded_and_unique() {
        for (index, profile) in PROFILES.iter().enumerate() {
            assert!(profile.cooldown_ticks > 0);
            assert!(profile.telegraph_ticks > 0);
            assert!(profile.active_ticks > 0);
            assert!(profile.recovery_ticks > 0);
            assert!((40.0..=240.0).contains(&profile.radius));
            assert!(profile.projectile_speed > 0.0);
            assert!(profile.projectile_speed <= 260.0);
            assert!(profile.damage > 0.0);
            assert!(profile.projectile_count > 0);
            assert!(profile.pulse_interval_ticks > 0);
            assert!(profile.strength > 0.0);
            assert!(PROFILES[..index]
                .iter()
                .all(|prior| prior.kind != profile.kind));
            assert!(PROFILES[..index]
                .iter()
                .all(|prior| !same_configuration(prior, profile)));
        }
    }

    fn same_configuration(left: &VirusAbilityProfile, right: &VirusAbilityProfile) -> bool {
        left.trigger == right.trigger
            && left.pattern == right.pattern
            && left.cooldown_ticks == right.cooldown_ticks
            && left.telegraph_ticks == right.telegraph_ticks
            && left.active_ticks == right.active_ticks
            && left.recovery_ticks == right.recovery_ticks
            && left.radius.to_bits() == right.radius.to_bits()
            && left.projectile_speed.to_bits() == right.projectile_speed.to_bits()
            && left.damage.to_bits() == right.damage.to_bits()
            && left.projectile_count == right.projectile_count
            && left.pulse_interval_ticks == right.pulse_interval_ticks
            && left.strength.to_bits() == right.strength.to_bits()
            && left.summon_cap == right.summon_cap
    }

    #[test]
    fn normal_resonance_links_the_150px_cluster_and_has_a_distinct_profile() {
        let profile = &PROFILES[0];
        assert_eq!(profile.species, VirusId::Normal);
        assert_eq!(profile.kind, AbilityKind::ClusterResonance);
        assert_eq!(profile.trigger, AbilityTrigger::Periodic);
        assert_eq!(profile.radius, 150.0);
        assert_eq!(profile.strength, 1.12);
        assert_eq!(milliseconds(profile.telegraph_ticks), 300);
        assert_eq!(milliseconds(profile.active_ticks), 1_500);
        assert_eq!(profile.pulse_interval_ticks, 15);
        assert_profiles_are_bounded_and_unique();
    }

    #[test]
    fn fast_dash_warns_for_350ms_and_stays_under_the_speed_ceiling() {
        let profile = &PROFILES[1];
        assert_eq!(profile.species, VirusId::Fast);
        assert_eq!(profile.kind, AbilityKind::TailwindDash);
        assert_eq!(profile.trigger, AbilityTrigger::PlayerNear);
        assert_eq!(milliseconds(profile.telegraph_ticks), 350);
        assert_eq!(milliseconds(profile.active_ticks), 400);
        assert_eq!(profile.projectile_speed, 250.0);
        assert!(profile.projectile_speed <= 260.0);
        assert_eq!(profile.radius, 108.0);
        assert!(profile.radius < 240.0);
        assert_eq!(profile.strength, 1.30);
    }

    #[test]
    fn mid_shockwave_has_the_specified_600ms_expansion_warning() {
        let profile = &PROFILES[2];
        assert_eq!(profile.species, VirusId::Mid);
        assert_eq!(profile.kind, AbilityKind::Shockwave);
        assert_eq!(profile.pattern, ProjectilePattern::Radial);
        assert_eq!(milliseconds(profile.telegraph_ticks), 600);
        assert_eq!(profile.radius, 190.0);
        assert_eq!(profile.active_ticks, 48);
        assert_eq!(profile.pulse_interval_ticks, profile.active_ticks);
        assert_eq!(profile.projectile_count, 8);
        assert_eq!(profile.strength, 1.25);
    }

    #[test]
    fn slow_gravity_field_uses_one_visible_safe_radius_for_three_seconds() {
        let profile = &PROFILES[3];
        assert_eq!(profile.species, VirusId::Slow);
        assert_eq!(profile.kind, AbilityKind::GravityWell);
        assert_eq!(profile.trigger, AbilityTrigger::PlayerNear);
        assert_eq!(milliseconds(profile.telegraph_ticks), 700);
        assert_eq!(profile.radius, 165.0);
        assert_eq!(milliseconds(profile.active_ticks), 3_000);
        assert_eq!(profile.pulse_interval_ticks, 45);
        assert_eq!(profile.strength, 0.58);
        assert!(profile.radius <= 240.0);
    }

    #[test]
    fn tadpole_hatch_spawns_four_larvae_with_a_hard_five_larva_cap() {
        let profile = &PROFILES[4];
        assert_eq!(profile.species, VirusId::Tadpole);
        assert_eq!(profile.kind, AbilityKind::LarvaHatch);
        assert_eq!(profile.trigger, AbilityTrigger::Periodic);
        assert_eq!(milliseconds(profile.telegraph_ticks), 500);
        assert_eq!(profile.projectile_count, 4);
        assert!((2..=5).contains(&profile.projectile_count));
        assert_eq!(profile.summon_cap, 5);
        assert_eq!(profile.cooldown_ticks, 420);
        assert_eq!(profile.radius, 220.0);
        assert_eq!(profile.projectile_speed, 180.0);
    }

    #[test]
    fn fan_profile_telegraphs_both_twin_arcs_and_keeps_blades_bounded() {
        let profile = &PROFILES[5];
        assert_eq!(profile.species, VirusId::Fan);
        assert_eq!(profile.kind, AbilityKind::TwinArc);
        assert_eq!(profile.pattern, ProjectilePattern::Fan);
        assert_eq!(milliseconds(profile.telegraph_ticks), 1_000);
        assert_eq!(milliseconds(profile.active_ticks), 1_500);
        assert_eq!(profile.active_ticks / profile.pulse_interval_ticks, 2);
        assert!((195.0..=260.0).contains(&profile.projectile_speed));
        assert_eq!(profile.projectile_speed, 235.0);
        assert_eq!(profile.projectile_count, 8);
        assert_eq!(profile.radius, 230.0);
        assert!(profile.radius <= 240.0);
    }

    #[test]
    fn spore_cloud_lasts_two_point_five_seconds_with_half_second_pulses() {
        let profile = &PROFILES[6];
        assert_eq!(profile.species, VirusId::Spore);
        assert_eq!(profile.kind, AbilityKind::SporeCloud);
        assert_eq!(profile.trigger, AbilityTrigger::Periodic);
        assert_eq!(profile.pattern, ProjectilePattern::DelayedArc);
        assert_eq!(milliseconds(profile.active_ticks), 2_500);
        assert_eq!(milliseconds(profile.pulse_interval_ticks), 500);
        assert_eq!(profile.active_ticks / profile.pulse_interval_ticks, 5);
        assert_eq!(milliseconds(profile.telegraph_ticks), 400);
        assert_eq!(profile.projectile_count, 3);
        assert_eq!(profile.radius, 135.0);
        assert_eq!(profile.summon_cap, 0);
    }
}
