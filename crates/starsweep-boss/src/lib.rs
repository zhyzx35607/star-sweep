//! Deterministic three-phase Boss scripts, attack primitives and breakable parts.

pub mod engine;
pub mod patterns;
pub mod scheduler;
pub mod script;

pub(crate) mod encounters {
    pub mod act_01_05;
    pub mod act_06_10;
    pub mod act_11_15;
    pub mod act_16_20;
}

pub use engine::{
    BossCommand, BossEvent, BossFrame, BossPhase, BossRuntime, BossTickEvents, PartHit,
};
pub use patterns::{EmissionError, PatternEmission, PatternEmitter, PatternInstance, SafeLane};
pub use scheduler::{BossSkillScheduler, SkillCandidate, SkillClass, SkillDecision, SynergyTag};
pub use script::{
    boss_script, intro_hint, phase_hint, validate_all_scripts, BossAbility, BossEncounterScript,
    BossPhaseScript, BossSummonRank, BreakablePartSpec, PartEffect, PartMount, PatternKind,
    PatternSpec, ScriptValidationError, ALL_BOSS_SCRIPTS,
};

#[cfg(test)]
mod integration_tests;
