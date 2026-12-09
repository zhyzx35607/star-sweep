//! Fixed-tick simulation and the shared StarSweep runtime.

mod boss_attacks;
mod clock;
mod collision;
mod entities;
mod events;
mod hash;
mod input;
mod ordnance;
mod sandbox;
mod slots;
mod virus_behavior;
mod world;

pub use boss_attacks::{BossAttackGeometry, BossAttackStage, BossAttackView};
pub use clock::{now_ms, FixedStepAccumulator, DT, MAX_CATCHUP_TICKS, TICK_HZ};
pub use entities::{
    EnemyRank, Ship, ShipSpec, SpawnError, VirusSpec, VirusView, MAX_SHIPS, MAX_VIRUSES,
};
pub use events::{FxEvent, FxKind, MAX_FX_EVENTS};
pub use input::{FrameInput, MoveIntent, PilotInput};
pub use ordnance::{EnemyOrbSpec, ProjectileSpec, ProjectileView, MAX_ENEMY_ORBS, MAX_PROJECTILES};
pub use sandbox::{SandboxConfig, SandboxError, SandboxLoadout, SandboxSubject, VirusSandbox};
pub use slots::{EntityId, Slots};
pub use starsweep_boss::PartEffect;
pub use starsweep_combat::{
    AreaKind, FieldKind, FusionId, WeaponEvent, WeaponFrame, WeaponState, WeaponTarget,
};
pub use starsweep_content::{BossId, VirusId, WeaponId};
pub use starsweep_director::{DirectorEvent, DirectorState, RunMode, TickEvents};
pub use virus_behavior::{AbilityKind as VirusAbilityKind, AbilityPhaseState as VirusAbilityPhase};
pub use world::boss_encounter::{BossHud, BossPartView};
pub use world::{CombatBuffKind, SimWorld, TickResult};

pub use starsweep_math::{Vec2, ARENA_H, ARENA_W};
