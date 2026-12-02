//! WebAssembly bindings and a fixed-layout renderer bridge for the Rust simulation.

use starsweep_core::{EnemyRank, FrameInput, MoveIntent, PilotInput, ShipSpec, SimWorld, Vec2};
use wasm_bindgen::prelude::*;

const SHIP_FLOATS: usize = 8;
const VIRUS_FLOATS: usize = 10;
const MAX_RENDER_VIRUSES: usize = 512;

/// Returns the linear memory backing the packed render snapshot.
#[wasm_bindgen]
pub fn linear_memory() -> JsValue {
    wasm_bindgen::memory()
}

/// Owns the authoritative simulation and exposes packed render data without JSON serialization.
#[wasm_bindgen]
pub struct WasmGame {
    world: SimWorld,
    pilot: starsweep_core::EntityId,
    render: Vec<f32>,
    pointer: Vec2,
    pointer_active: bool,
    overdrive: bool,
}

#[wasm_bindgen]
impl WasmGame {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u32) -> Result<WasmGame, JsValue> {
        let mut world = SimWorld::new(seed);
        let pilot = world
            .spawn_ship(ShipSpec::default())
            .map_err(|_| JsValue::from_str("unable to allocate player ship"))?;
        let render = vec![0.0; 8 + SHIP_FLOATS + MAX_RENDER_VIRUSES * VIRUS_FLOATS];
        Ok(Self {
            world,
            pilot,
            render,
            pointer: Vec2::ZERO,
            pointer_active: false,
            overdrive: false,
        })
    }

    pub fn set_pointer(&mut self, x: f32, y: f32, active: bool) {
        if x.is_finite() && y.is_finite() {
            self.pointer = Vec2::new(x.clamp(0.0, 450.0), y.clamp(0.0, 800.0));
            self.pointer_active = active;
        }
    }

    pub fn set_overdrive(&mut self, active: bool) {
        self.overdrive = active;
    }

    pub fn step(&mut self) -> u64 {
        let mut input = FrameInput::IDLE;
        input.pilots[0] = PilotInput {
            movement: if self.pointer_active {
                MoveIntent::Pointer(self.pointer)
            } else {
                MoveIntent::Hold
            },
            fire: true,
            overdrive: self.overdrive,
        };
        self.world.step(input);
        let state_hash = self.world.state_hash();
        self.refresh_render_data(state_hash);
        state_hash
    }

    /// Float layout: tick, hash-low, ship-count, virus-count, then packed ship and virus rows.
    pub fn render_data(&self) -> *const f32 {
        self.render.as_ptr()
    }
    pub fn render_data_len(&self) -> usize {
        self.render.len()
    }
    pub fn render_data_ptr(&self) -> u32 {
        self.render.as_ptr() as usize as u32
    }
    pub fn tick(&self) -> u64 {
        self.world.tick()
    }

    pub fn spawn_demo_virus(&mut self, species: u8, x: f32, y: f32) -> bool {
        let Some(kind) = starsweep_content::VirusId::ALL
            .get(usize::from(species))
            .copied()
        else {
            return false;
        };
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        self.world
            .spawn_virus(starsweep_core::VirusSpec::normal(
                kind,
                Vec2::new(x.clamp(0.0, 450.0), y.clamp(0.0, 800.0)),
            ))
            .is_ok()
    }
}

impl WasmGame {
    fn refresh_render_data(&mut self, state_hash: u64) {
        let ship = self.world.ship(self.pilot);
        self.render[0] = self.world.tick() as f32;
        self.render[1] = state_hash as u32 as f32;
        self.render[2] = u8::from(ship.is_some()) as f32;
        let render = &mut self.render;
        let mut count = 0;
        let mut offset = 8;
        if let Some(ship) = ship {
            render[offset..offset + SHIP_FLOATS].copy_from_slice(&[
                ship.position.x,
                ship.position.y,
                ship.velocity.x,
                ship.velocity.y,
                ship.radius,
                ship.hit_points as f32,
                ship.shield as f32,
                ship.lives as f32,
            ]);
        }
        offset += SHIP_FLOATS;
        self.world.for_each_virus(|virus| {
            if count >= MAX_RENDER_VIRUSES {
                return;
            }
            let rank = match virus.rank {
                EnemyRank::Normal => 0.0,
                EnemyRank::Elite => 1.0,
                EnemyRank::MiniBoss => 2.0,
                EnemyRank::Boss => 3.0,
            };
            render[offset..offset + VIRUS_FLOATS].copy_from_slice(&[
                virus.position.x,
                virus.position.y,
                virus.velocity.x,
                virus.velocity.y,
                virus.radius,
                virus.hit_points as f32,
                virus.max_hit_points as f32,
                rank,
                virus.kind as u8 as f32,
                virus.stagger as f32,
            ]);
            offset += VIRUS_FLOATS;
            count += 1;
        });
        render[3] = count as f32;
    }
}
