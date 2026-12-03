//! Deterministic campaign pacing, bounded spawn scheduling, and spline formations.

pub mod campaign;
pub mod director;
pub mod formation_runtime;
pub mod formations;

pub use campaign::{budget_for_level, campaign_budget, endless_budget, LevelBudget, RunMode};
pub use director::{
    boss_act_roster, boss_pack_size, build_pure_boss_phases, BossEntryReason, BossPhasePlan,
    DirectorEvent, DirectorFrame, DirectorState, PacingBeat, SpawnDirector, SpawnKind,
    SpawnRequest, TickEvents, GLOBAL_BOSS_CAP,
};
pub use formation_runtime::{FormationEntry, FormationFrame, FORMATION_LOCK_TICKS};
pub use formations::{formation_geometry, FormationGeometry, FormationGroup};

#[cfg(test)]
mod integration_tests;
