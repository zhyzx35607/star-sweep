use super::{AbilityKind, AbilityTrigger, ProjectilePattern, VirusAbilityProfile};
use starsweep_content::VirusId;

pub(super) const PROFILES: [VirusAbilityProfile; 7] = [
    VirusAbilityProfile {
        species: VirusId::Vampire,
        kind: AbilityKind::BloodSiphon,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Beam,
        cooldown_ticks: 300,
        telegraph_ticks: 30,
        active_ticks: 120,
        recovery_ticks: 30,
        radius: 240.0,
        projectile_speed: 240.0,
        damage: 8.0,
        projectile_count: 1,
        pulse_interval_ticks: 30,
        strength: 0.60,
        summon_cap: 2,
    },
    VirusAbilityProfile {
        species: VirusId::Berserk,
        kind: AbilityKind::BerserkCharge,
        trigger: AbilityTrigger::BelowHalfHealth,
        pattern: ProjectilePattern::Aimed,
        cooldown_ticks: 300,
        telegraph_ticks: 33,
        active_ticks: 180,
        recovery_ticks: 45,
        radius: 220.0,
        projectile_speed: 220.0,
        damage: 24.0,
        projectile_count: 1,
        pulse_interval_ticks: 30,
        strength: 0.25,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Explode,
        kind: AbilityKind::NovaCountdown,
        trigger: AbilityTrigger::Never,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 1,
        telegraph_ticks: 54,
        active_ticks: 1,
        recovery_ticks: 1,
        radius: 210.0,
        projectile_speed: 210.0,
        damage: 1.0,
        projectile_count: 1,
        pulse_interval_ticks: 1,
        strength: 1.0,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Charger,
        kind: AbilityKind::LaneCharge,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Beam,
        cooldown_ticks: 240,
        telegraph_ticks: 42,
        active_ticks: 15,
        recovery_ticks: 36,
        radius: 450.0,
        projectile_speed: 450.0,
        damage: 30.0,
        projectile_count: 1,
        pulse_interval_ticks: 15,
        strength: 1.0,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Magnet,
        kind: AbilityKind::MagnetPulse,
        trigger: AbilityTrigger::PlayerNear,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 180,
        telegraph_ticks: 18,
        active_ticks: 60,
        recovery_ticks: 30,
        radius: 240.0,
        projectile_speed: 180.0,
        damage: 1.0,
        projectile_count: 1,
        pulse_interval_ticks: 12,
        strength: 14.0,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Reflector,
        kind: AbilityKind::PrismGuard,
        trigger: AbilityTrigger::Never,
        pattern: ProjectilePattern::Beam,
        cooldown_ticks: 180,
        telegraph_ticks: 1,
        active_ticks: 180,
        recovery_ticks: 180,
        radius: 160.0,
        projectile_speed: 240.0,
        damage: 1.0,
        projectile_count: 1,
        pulse_interval_ticks: 1,
        strength: 100.0,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Frost,
        kind: AbilityKind::FrostPulse,
        trigger: AbilityTrigger::PlayerNear,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 180,
        telegraph_ticks: 30,
        active_ticks: 66,
        recovery_ticks: 30,
        radius: 240.0,
        projectile_speed: 160.0,
        damage: 1.0,
        projectile_count: 2,
        pulse_interval_ticks: 66,
        strength: 0.45,
        summon_cap: 0,
    },
];

#[cfg(test)]
mod tests {
    use super::super::{AbilityKind, AbilityTrigger, ProjectilePattern};
    use super::PROFILES;
    use starsweep_content::VirusId;

    #[test]
    fn vampire_siphon_caps_overflow_shield_at_sixty_percent() {
        let profile = PROFILES[0];
        assert_eq!(profile.species, VirusId::Vampire);
        assert_eq!(profile.kind, AbilityKind::BloodSiphon);
        assert_eq!(profile.pattern, ProjectilePattern::Beam);
        assert_eq!(profile.trigger, AbilityTrigger::Periodic);
        assert_eq!(profile.strength, 0.60);
        assert_eq!(profile.projectile_count, 1);
    }

    #[test]
    fn berserk_telegraphs_below_half_health_for_thirty_three_ticks() {
        let profile = PROFILES[1];
        assert_eq!(profile.species, VirusId::Berserk);
        assert_eq!(profile.trigger, AbilityTrigger::BelowHalfHealth);
        assert_eq!(profile.telegraph_ticks, 33);
        assert_eq!(profile.projectile_speed, 220.0);
        assert_eq!(profile.strength, 0.25);
    }

    #[test]
    fn explode_is_death_triggered_and_limited_to_one_life_damage() {
        let profile = PROFILES[2];
        assert_eq!(profile.species, VirusId::Explode);
        assert_eq!(profile.trigger, AbilityTrigger::Never);
        assert_eq!(profile.telegraph_ticks, 54);
        assert!(profile.radius <= 210.0);
        assert_eq!(profile.damage, 1.0);
    }

    #[test]
    fn charger_warns_for_forty_two_ticks_then_locks_for_fifteen() {
        let profile = PROFILES[3];
        assert_eq!(profile.species, VirusId::Charger);
        assert_eq!(profile.pattern, ProjectilePattern::Beam);
        assert_eq!(profile.telegraph_ticks, 42);
        assert_eq!(profile.active_ticks, 15);
        assert_eq!(profile.projectile_speed, 450.0);
    }

    #[test]
    fn magnet_stays_within_two_hundred_forty_pixels_and_holds_safe_offset() {
        let profile = PROFILES[4];
        assert_eq!(profile.species, VirusId::Magnet);
        assert_eq!(profile.trigger, AbilityTrigger::PlayerNear);
        assert_eq!(profile.radius, 240.0);
        assert_eq!(profile.strength, 14.0);
    }

    #[test]
    fn reflector_uses_a_deterministic_hundred_degree_arc_and_three_second_break() {
        let profile = PROFILES[5];
        assert_eq!(profile.species, VirusId::Reflector);
        assert_eq!(profile.trigger, AbilityTrigger::Never);
        assert_eq!(profile.strength, 100.0);
        assert_eq!(profile.recovery_ticks, 180);
    }

    #[test]
    fn frost_applies_forty_five_percent_slow_before_sixty_six_tick_freeze_window() {
        let profile = PROFILES[6];
        assert_eq!(profile.species, VirusId::Frost);
        assert_eq!(profile.trigger, AbilityTrigger::PlayerNear);
        assert_eq!(profile.strength, 0.45);
        assert_eq!(profile.projectile_count, 2);
        assert_eq!(profile.active_ticks, 66);
    }
}
