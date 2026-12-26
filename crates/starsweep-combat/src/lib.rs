//! Deterministic fixed-tick combat primitives for StarSweep.
//!
//! The core crate owns its actor records and implements [`CombatVitals`] to let
//! this crate resolve hits directly against them without duplicating vital state.
//! All elapsed time is expressed in 60 Hz world ticks.
#![forbid(unsafe_code)]

mod combo;
mod damage;
mod elements;
mod graze;
mod main_weapon;
mod overdrive;
mod ship;
mod weapons;

pub use combo::{ComboRank, ComboTracker, COMBO_TIMEOUT_TICKS};
pub use damage::{resolve_hit, tick_target, CombatVitals, DamageKind, DamageOutcome, DamagePacket};
pub use elements::{
    Element, ElementalStates, ReactionBatch, ReactionEvent, ReactionKind, StatusApplication,
    StatusSlot, StatusSnapshot, ELEMENTS, ELEMENT_REACTION_COOLDOWN_TICKS,
    MAX_REACTIONS_PER_APPLICATION, STATUS_TICK_INTERVAL,
};
pub use graze::{
    GrazeContact, GrazeRing, GrazeTracker, GRAZE_RING_EXTRA_RADIUS, MAX_TRACKED_GRAZE_CONTACTS,
};
pub use main_weapon::{
    MainRateMilestone, MainWeaponClock, MainWeaponStats, MAIN_POWER_MAX, MAIN_RATE_MAX,
    MAIN_SHOTS_PER_TICK_MAX,
};
pub use overdrive::{
    Overdrive, OverdriveActivation, OVERDRIVE_CHARGE_MAX_BASIS_POINTS,
    OVERDRIVE_CRITICAL_CHANCE_MULTIPLIER_BASIS_POINTS, OVERDRIVE_DURATION_TICKS,
    OVERDRIVE_FIRE_RATE_MULTIPLIER_BASIS_POINTS,
};
pub use ship::ShipCombat;
pub use starsweep_math::Vec2;
pub use weapons::{
    fusion_for, fusion_spec, power_multiplier, tick_weapon, AreaKind, FieldKind, FusionEffect,
    FusionId, FusionSpec, WeaponEmission, WeaponEvent, WeaponFrame, WeaponState, WeaponTarget,
    MAX_WEAPON_EVENTS, MAX_WEAPON_TARGETS, WEAPON_FUSIONS, WEAPON_POWER_MAX,
    WEAPON_POWER_PER_LEVEL, WEAPON_RATE_CADENCE_BASIS_POINTS,
    WEAPON_RATE_DAMAGE_BONUS_BASIS_POINTS, WEAPON_RATE_MAX,
};
