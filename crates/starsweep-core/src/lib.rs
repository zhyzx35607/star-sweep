//! Fixed-tick simulation and the shared StarSweep runtime.

mod clock;
mod collision;
mod entities;
mod events;
mod hash;
mod input;
mod ordnance;
mod slots;
mod world;

pub use clock::{now_ms, FixedStepAccumulator, DT, MAX_CATCHUP_TICKS, TICK_HZ};
pub use entities::{
    EnemyRank, Ship, ShipSpec, SpawnError, VirusSpec, VirusView, MAX_SHIPS, MAX_VIRUSES,
};
pub use events::{FxEvent, FxKind, MAX_FX_EVENTS};
pub use input::{FrameInput, MoveIntent, PilotInput};
pub use ordnance::{EnemyOrbSpec, ProjectileSpec, MAX_ENEMY_ORBS, MAX_PROJECTILES};
pub use slots::{EntityId, Slots};
pub use world::{SimWorld, TickResult};

pub use starsweep_math::{Vec2, ARENA_H, ARENA_W};
