//! Deterministic binary replay, checksums, and lockstep protocol primitives.

#![forbid(unsafe_code)]

use starsweep_core::{FrameInput, MoveIntent, PilotInput, SimWorld, Vec2, MAX_SHIPS};
use starsweep_roguelike::{CardId, CARD_COUNT};
use std::collections::VecDeque;

const MAGIC: &[u8; 4] = b"SSRP";
const VERSION: u8 = 5;
const SETUP_VERSION: u8 = 2;
const PROGRESSION_SETUP_VERSION: u8 = 3;
const DRAFT_CHOICE_VERSION: u8 = 4;
const LEGACY_VERSION: u8 = 1;
const SHIP_SETUP_COUNT: usize = 10;
const HUMAN_PILOT_BIT: u16 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReplayShipSetup {
    pub primary_weapon: u8,
    pub support_weapon: u8,
    pub evolutions: u8,
    pub personality: u8,
}

impl Default for ReplayShipSetup {
    fn default() -> Self {
        Self {
            primary_weapon: 0,
            support_weapon: u8::MAX,
            evolutions: 0,
            personality: u8::MAX,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReplayProgression {
    pub main_power: u16,
    pub main_rate: u16,
    pub wing_power: u16,
    pub wing_rate: u16,
}

impl Default for ReplayProgression {
    fn default() -> Self {
        Self {
            main_power: 1,
            main_rate: 8,
            wing_power: 1,
            wing_rate: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReplaySetup {
    pub squad_size: u8,
    pub human_pilot_mask: u16,
    pub configured_ship_mask: u16,
    pub run_parameter: u64,
    pub ships: [ReplayShipSetup; SHIP_SETUP_COUNT],
    pub progression: ReplayProgression,
}

impl Default for ReplaySetup {
    fn default() -> Self {
        Self {
            squad_size: 1,
            human_pilot_mask: HUMAN_PILOT_BIT,
            // A newly created run always has the default pilot loadout even if
            // the user never opens the Hangar configuration screen.
            configured_ship_mask: HUMAN_PILOT_BIT,
            run_parameter: 0,
            ships: [ReplayShipSetup::default(); SHIP_SETUP_COUNT],
            progression: ReplayProgression::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplayError {
    Truncated,
    BadMagic,
    UnsupportedVersion(u8),
    InvalidInput,
    TickOutOfOrder,
    InvalidDraftChoice {
        tick: u64,
    },
    ChecksumMismatch {
        tick: u64,
        expected: u64,
        actual: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayFrame {
    pub tick: u64,
    pub input: FrameInput,
    pub checkpoint: Option<u64>,
    pub roguelike_choice: Option<u8>,
}

/// SSRP recording of sparse full input changes, card choices, and periodic checksums.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub engine_version: u16,
    pub mode: u8,
    pub level: u16,
    pub seed: u64,
    pub setup: ReplaySetup,
    /// False for legacy versions whose run setup predates complete progression snapshots.
    pub setup_present: bool,
    pub frames: Vec<ReplayFrame>,
}

impl Replay {
    pub fn new(mode: u8, level: u16, seed: u64) -> Self {
        Self {
            engine_version: 1,
            mode,
            level,
            seed,
            setup: ReplaySetup::default(),
            setup_present: true,
            frames: Vec::new(),
        }
    }

    pub fn record(
        &mut self,
        tick: u64,
        input: FrameInput,
        state_hash: u64,
    ) -> Result<(), ReplayError> {
        self.record_with_choice(tick, input, state_hash, None)
    }

    pub fn record_with_choice(
        &mut self,
        tick: u64,
        input: FrameInput,
        state_hash: u64,
        roguelike_choice: Option<u8>,
    ) -> Result<(), ReplayError> {
        if tick == 0
            || !valid_frame_input(input)
            || roguelike_choice.is_some_and(|choice| usize::from(choice) >= CARD_COUNT)
        {
            return Err(ReplayError::InvalidInput);
        }
        if self.frames.last().is_some_and(|frame| frame.tick >= tick) {
            return Err(ReplayError::TickOutOfOrder);
        }
        let checkpoint = (tick % 60 == 0).then_some(state_hash);
        if self.frames.last().is_none_or(|frame| frame.input != input)
            || checkpoint.is_some()
            || roguelike_choice.is_some()
        {
            self.frames.push(ReplayFrame {
                tick,
                input,
                checkpoint,
                roguelike_choice,
            });
        }
        Ok(())
    }

    /// Attaches a card choice made after the simulation step at the same tick.
    pub fn record_draft_choice(
        &mut self,
        tick: u64,
        input: FrameInput,
        state_hash: u64,
        choice: u8,
    ) -> Result<(), ReplayError> {
        if tick == 0 || usize::from(choice) >= CARD_COUNT || !valid_frame_input(input) {
            return Err(ReplayError::InvalidInput);
        }
        match self.frames.last_mut() {
            Some(frame) if frame.tick == tick => {
                if frame.roguelike_choice.is_some() {
                    return Err(ReplayError::InvalidInput);
                }
                frame.roguelike_choice = Some(choice);
            }
            Some(frame) if frame.tick > tick => return Err(ReplayError::TickOutOfOrder),
            _ => self.frames.push(ReplayFrame {
                tick,
                input,
                checkpoint: Some(state_hash),
                roguelike_choice: Some(choice),
            }),
        }
        Ok(())
    }

    pub fn encode(&self) -> Vec<u8> {
        self.try_encode()
            .expect("Replay::encode requires valid setup, ordered ticks, and finite inputs")
    }

    /// Encodes a validated recording without silently truncating invalid setup or tick data.
    pub fn try_encode(&self) -> Result<Vec<u8>, ReplayError> {
        self.validate()?;
        let mut out = Vec::with_capacity(64 + self.frames.len() * 24);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        put_u16(&mut out, self.engine_version);
        out.push(self.mode);
        put_u16(&mut out, self.level);
        put_u64(&mut out, self.seed);
        put_u32(&mut out, self.frames.len() as u32);
        out.push(self.setup.squad_size);
        put_u16(&mut out, self.setup.human_pilot_mask);
        put_u16(&mut out, self.setup.configured_ship_mask);
        put_u64(&mut out, self.setup.run_parameter);
        for ship in self.setup.ships {
            out.push(ship.primary_weapon);
            out.push(ship.support_weapon);
            out.push(ship.evolutions);
            out.push(ship.personality);
        }
        put_u16(&mut out, self.setup.progression.main_power);
        put_u16(&mut out, self.setup.progression.main_rate);
        put_u16(&mut out, self.setup.progression.wing_power);
        put_u16(&mut out, self.setup.progression.wing_rate);
        let mut previous_tick = 0;
        let mut active_input = FrameInput::default();
        for frame in &self.frames {
            put_u64(&mut out, frame.tick - previous_tick);
            previous_tick = frame.tick;
            let mut flags = 0;
            if frame.input != active_input {
                flags |= 0x01;
                active_input = frame.input;
            }
            if frame.checkpoint.is_some() {
                flags |= 0x02;
            }
            if frame.roguelike_choice.is_some() {
                flags |= 0x04;
            }
            out.push(flags);
            if flags & 0x01 != 0 {
                encode_input(&mut out, frame.input);
            }
            if let Some(hash) = frame.checkpoint {
                put_u64(&mut out, hash);
            }
            if let Some(choice) = frame.roguelike_choice {
                out.push(choice);
            }
        }
        Ok(out)
    }

    fn validate(&self) -> Result<(), ReplayError> {
        if !valid_setup(self.setup)
            || self.frames.len() > u32::MAX as usize
            || self
                .frames
                .iter()
                .any(|frame| !valid_frame_input(frame.input))
            || self.frames.iter().any(|frame| {
                frame
                    .roguelike_choice
                    .is_some_and(|choice| usize::from(choice) >= CARD_COUNT)
            })
            || self
                .frames
                .windows(2)
                .any(|pair| pair[0].tick == 0 || pair[0].tick >= pair[1].tick)
            || self.frames.last().is_some_and(|frame| frame.tick == 0)
        {
            return Err(ReplayError::InvalidInput);
        }
        Ok(())
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ReplayError> {
        let mut c = Cursor { bytes, at: 0 };
        if c.take(4)? != MAGIC {
            return Err(ReplayError::BadMagic);
        }
        let version = c.u8()?;
        if !(LEGACY_VERSION..=VERSION).contains(&version) {
            return Err(ReplayError::UnsupportedVersion(version));
        }
        let engine_version = c.u16()?;
        let mode = c.u8()?;
        let level = c.u16()?;
        let seed = c.u64()?;
        let count = c.u32()? as usize;
        if count > bytes.len() / 10 {
            return Err(ReplayError::Truncated);
        }
        let setup_present = version >= PROGRESSION_SETUP_VERSION;
        let setup = if version >= SETUP_VERSION {
            let squad_size = c.u8()?;
            if !(1..=SHIP_SETUP_COUNT as u8).contains(&squad_size) {
                return Err(ReplayError::InvalidInput);
            }
            let human_pilot_mask = if version >= PROGRESSION_SETUP_VERSION {
                c.u16()?
            } else {
                HUMAN_PILOT_BIT
            };
            let configured_ship_mask = if version >= PROGRESSION_SETUP_VERSION {
                c.u16()?
            } else {
                // SSRP v2 predates the explicit configured mask. Its browser
                // reader treated each member of the encoded squad as configured.
                (1_u16 << squad_size) - 1
            };
            let run_parameter = if version >= PROGRESSION_SETUP_VERSION {
                c.u64()?
            } else {
                0
            };
            let mut ships = [ReplayShipSetup::default(); SHIP_SETUP_COUNT];
            for ship in &mut ships {
                ship.primary_weapon = c.u8()?;
                ship.support_weapon = c.u8()?;
                ship.evolutions = c.u8()?;
                ship.personality = c.u8()?;
                if ship.primary_weapon >= 18
                    || ship.support_weapon != u8::MAX && ship.support_weapon >= 18
                    || ship.support_weapon == ship.primary_weapon
                    || ship.evolutions & !0b11 != 0
                    || ship.personality > 5 && ship.personality != u8::MAX
                {
                    return Err(ReplayError::InvalidInput);
                }
            }
            if version == SETUP_VERSION {
                // SSRP v2 had no human mask and the browser's legacy reader
                // treats slot zero as the human pilot. Drop its AI personality
                // when translating that setup into the current v4 contract.
                ships[0].personality = u8::MAX;
            }
            let progression = if version >= PROGRESSION_SETUP_VERSION {
                ReplayProgression {
                    main_power: c.u16()?,
                    main_rate: c.u16()?,
                    wing_power: c.u16()?,
                    wing_rate: c.u16()?,
                }
            } else {
                ReplayProgression::default()
            };
            ReplaySetup {
                squad_size,
                human_pilot_mask,
                configured_ship_mask,
                run_parameter,
                ships,
                progression,
            }
        } else {
            ReplaySetup::default()
        };
        if !valid_setup(setup) {
            return Err(ReplayError::InvalidInput);
        }
        let mut frames = Vec::with_capacity(count);
        let mut tick = 0_u64;
        let mut active_input = FrameInput::default();
        for _ in 0..count {
            let delta = c.u64()?;
            if delta == 0 {
                return Err(ReplayError::InvalidInput);
            }
            tick = tick.checked_add(delta).ok_or(ReplayError::InvalidInput)?;
            let (input, checkpoint, roguelike_choice) = if version >= VERSION {
                let flags = c.u8()?;
                if flags & !0x07 != 0 {
                    return Err(ReplayError::InvalidInput);
                }
                if flags & 0x01 != 0 {
                    active_input = decode_input(&mut c)?;
                }
                let checkpoint = if flags & 0x02 != 0 {
                    Some(c.u64()?)
                } else {
                    None
                };
                let roguelike_choice = if flags & 0x04 != 0 {
                    let choice = c.u8()?;
                    if usize::from(choice) >= CARD_COUNT {
                        return Err(ReplayError::InvalidInput);
                    }
                    Some(choice)
                } else {
                    None
                };
                (active_input, checkpoint, roguelike_choice)
            } else {
                let input = decode_input(&mut c)?;
                let checkpoint = match c.u8()? {
                    0 => None,
                    1 => Some(c.u64()?),
                    _ => return Err(ReplayError::InvalidInput),
                };
                let roguelike_choice = if version >= DRAFT_CHOICE_VERSION {
                    match c.u8()? {
                        u8::MAX => None,
                        choice if usize::from(choice) < CARD_COUNT => Some(choice),
                        _ => return Err(ReplayError::InvalidInput),
                    }
                } else {
                    None
                };
                active_input = input;
                (input, checkpoint, roguelike_choice)
            };
            frames.push(ReplayFrame {
                tick,
                input,
                checkpoint,
                roguelike_choice,
            });
        }
        if c.at != bytes.len() {
            return Err(ReplayError::InvalidInput);
        }
        Ok(Self {
            engine_version,
            mode,
            level,
            seed,
            setup,
            setup_present,
            frames,
        })
    }

    /// Plays inputs into a fresh, identically configured world and checks checkpoints.
    pub fn verify(&self, world: &mut SimWorld) -> Result<(), ReplayError> {
        self.validate()?;
        let mut next = 0;
        let mut active = FrameInput::default();
        let end = self.frames.last().map_or(0, |frame| frame.tick);
        for tick in 1..=end {
            if self
                .frames
                .get(next)
                .is_some_and(|frame| frame.tick == tick)
            {
                active = self.frames[next].input;
                next += 1;
            }
            world.step(active);
            if let Some(frame) = self
                .frames
                .get(next.saturating_sub(1))
                .filter(|frame| frame.tick == tick)
            {
                if let Some(expected) = frame.checkpoint {
                    let actual = world.state_hash();
                    if expected != actual {
                        return Err(ReplayError::ChecksumMismatch {
                            tick,
                            expected,
                            actual,
                        });
                    }
                }
                if let Some(choice) = frame.roguelike_choice {
                    let card = CardId::ALL[usize::from(choice)];
                    if !world
                        .roguelike_draft_offers()
                        .is_some_and(|offers| offers.contains(&card))
                    {
                        return Err(ReplayError::InvalidDraftChoice { tick });
                    }
                    let _ = world.choose_roguelike_card(card);
                }
            }
        }
        Ok(())
    }
}

fn valid_setup(setup: ReplaySetup) -> bool {
    (1..=SHIP_SETUP_COUNT as u8).contains(&setup.squad_size)
        && setup.human_pilot_mask & HUMAN_PILOT_BIT != 0
        && setup.human_pilot_mask & !((1_u16 << setup.squad_size) - 1) == 0
        && setup.configured_ship_mask & HUMAN_PILOT_BIT != 0
        && setup.configured_ship_mask & !((1_u16 << setup.squad_size) - 1) == 0
        && (1..=2_700).contains(&setup.progression.main_power)
        && (1..=120).contains(&setup.progression.main_rate)
        && (1..=2_700).contains(&setup.progression.wing_power)
        && (1..=36).contains(&setup.progression.wing_rate)
        && setup.ships.iter().enumerate().all(|(slot, ship)| {
            let slot_mask = 1_u16 << slot;
            let configured = setup.configured_ship_mask & slot_mask != 0;
            let human = setup.human_pilot_mask & slot_mask != 0;
            ship.primary_weapon < 18
                && (ship.support_weapon == u8::MAX || ship.support_weapon < 18)
                && ship.support_weapon != ship.primary_weapon
                && ship.evolutions & !0b11 == 0
                && if configured && human {
                    ship.personality == u8::MAX
                } else if configured {
                    ship.personality <= 5
                } else {
                    ship.personality <= 5 || ship.personality == u8::MAX
                }
        })
}

fn valid_frame_input(input: FrameInput) -> bool {
    input.pilots.iter().all(|pilot| match pilot.movement {
        MoveIntent::Hold => true,
        MoveIntent::Axis(vector) | MoveIntent::Pointer(vector) => vector.is_finite(),
    })
}

fn valid_lockstep_input(input: LockstepInput) -> bool {
    match input.movement {
        LockstepMovement::Axis { x, y } => {
            let x = i64::from(x);
            let y = i64::from(y);
            let maximum = i64::from(i16::MAX) + 1;
            x * x + y * y <= maximum * maximum
        }
        LockstepMovement::Hold | LockstepMovement::Pointer { .. } => true,
    }
}

/// One peer's deterministic pilot command. Movement uses fixed-point values so
/// the same packet decodes identically on every peer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LockstepMovement {
    Hold,
    Axis { x: i16, y: i16 },
    Pointer { x: i32, y: i32 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LockstepInput {
    pub movement: LockstepMovement,
    pub fire: bool,
    pub overdrive: bool,
    pub paused: bool,
}

impl LockstepInput {
    pub const NEUTRAL: Self = Self {
        movement: LockstepMovement::Hold,
        fire: false,
        overdrive: false,
        paused: false,
    };

    const AXIS_SCALE: f32 = i16::MAX as f32;
    const POINTER_SCALE: f32 = 256.0;
    const MAX_POINTER_COORDINATE: f32 = i32::MAX as f32 / Self::POINTER_SCALE;

    pub fn from_pilot(input: PilotInput, paused: bool) -> Option<Self> {
        let movement = match input.movement {
            MoveIntent::Hold => LockstepMovement::Hold,
            MoveIntent::Axis(vector) => {
                if !vector.is_finite() {
                    return None;
                }
                let normalized = vector.clamp_length(1.0);
                LockstepMovement::Axis {
                    x: (normalized.x.clamp(-1.0, 1.0) * Self::AXIS_SCALE).round() as i16,
                    y: (normalized.y.clamp(-1.0, 1.0) * Self::AXIS_SCALE).round() as i16,
                }
            }
            MoveIntent::Pointer(point) => {
                if !point.is_finite()
                    || point.x.abs() > Self::MAX_POINTER_COORDINATE
                    || point.y.abs() > Self::MAX_POINTER_COORDINATE
                {
                    return None;
                }
                LockstepMovement::Pointer {
                    x: (point.x * Self::POINTER_SCALE).round() as i32,
                    y: (point.y * Self::POINTER_SCALE).round() as i32,
                }
            }
        };
        Some(Self {
            movement,
            fire: input.fire,
            overdrive: input.overdrive,
            paused,
        })
    }

    fn pilot_input(self) -> PilotInput {
        let movement = match self.movement {
            LockstepMovement::Hold => MoveIntent::Hold,
            LockstepMovement::Axis { x, y } => MoveIntent::Axis(Vec2::new(
                f32::from(x) / Self::AXIS_SCALE,
                f32::from(y) / Self::AXIS_SCALE,
            )),
            LockstepMovement::Pointer { x, y } => MoveIntent::Pointer(Vec2::new(
                x as f32 / Self::POINTER_SCALE,
                y as f32 / Self::POINTER_SCALE,
            )),
        };
        PilotInput {
            movement,
            fire: self.fire,
            overdrive: self.overdrive,
        }
    }
}

/// Input packet for deterministic delayed-input co-op.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InputPacket {
    pub peer: u8,
    pub tick: u64,
    pub sequence: u32,
    pub checksum: u64,
    pub input: LockstepInput,
}

impl InputPacket {
    /// Encodes a network packet in a stable little-endian wire format.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(31);
        out.push(self.peer);
        put_u64(&mut out, self.tick);
        put_u32(&mut out, self.sequence);
        put_u64(&mut out, self.checksum);
        let (kind, x, y) = match self.input.movement {
            LockstepMovement::Hold => (0, 0, 0),
            LockstepMovement::Axis { x, y } => (1, i32::from(x), i32::from(y)),
            LockstepMovement::Pointer { x, y } => (2, x, y),
        };
        out.push(kind);
        put_i32(&mut out, x);
        put_i32(&mut out, y);
        out.push(
            u8::from(self.input.fire)
                | (u8::from(self.input.overdrive) << 1)
                | (u8::from(self.input.paused) << 2),
        );
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ReplayError> {
        let mut cursor = Cursor { bytes, at: 0 };
        let peer = cursor.u8()?;
        let tick = cursor.u64()?;
        let sequence = cursor.u32()?;
        let checksum = cursor.u64()?;
        let kind = cursor.u8()?;
        let x = cursor.i32()?;
        let y = cursor.i32()?;
        let flags = cursor.u8()?;
        if peer >= LOCKSTEP_PEERS as u8
            || tick == 0
            || sequence == 0
            || flags & !0b111 != 0
            || cursor.at != bytes.len()
        {
            return Err(ReplayError::InvalidInput);
        }
        let movement = match kind {
            0 if x == 0 && y == 0 => LockstepMovement::Hold,
            1 => LockstepMovement::Axis {
                x: i16::try_from(x).map_err(|_| ReplayError::InvalidInput)?,
                y: i16::try_from(y).map_err(|_| ReplayError::InvalidInput)?,
            },
            2 => LockstepMovement::Pointer { x, y },
            _ => return Err(ReplayError::InvalidInput),
        };
        let packet = Self {
            peer,
            tick,
            sequence,
            checksum,
            input: LockstepInput {
                movement,
                fire: flags & 1 != 0,
                overdrive: flags & 2 != 0,
                paused: flags & 4 != 0,
            },
        };
        if !valid_lockstep_input(packet.input) {
            return Err(ReplayError::InvalidInput);
        }
        Ok(packet)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LockstepEvent {
    Accepted,
    NeedsRollback { from_tick: u64 },
    Duplicate,
    ChecksumMismatch,
    WindowExceeded { oldest_tick: u64, newest_tick: u64 },
    IncompleteInputs { through_tick: u64 },
    InvalidPacket,
}

pub const LOCKSTEP_ROLLBACK_FRAMES: usize = 12;
const LOCKSTEP_PEERS: usize = 2;
const MAX_INPUT_DELAY: u8 = LOCKSTEP_ROLLBACK_FRAMES as u8;

#[derive(Clone, Debug)]
pub struct Lockstep {
    pub input_delay: u8,
    pub rollback_limit: u8,
    pub confirmed_tick: u64,
    pub disconnected: [bool; 2],
    packets: VecDeque<InputPacket>,
    last_sequence: [Option<u32>; 2],
    takeover_start_tick: [Option<u64>; 2],
    simulated_tick: u64,
}

impl Default for Lockstep {
    fn default() -> Self {
        Self {
            input_delay: 3,
            rollback_limit: 12,
            confirmed_tick: 0,
            disconnected: [false; 2],
            packets: VecDeque::new(),
            last_sequence: [None; 2],
            takeover_start_tick: [None; 2],
            simulated_tick: 0,
        }
    }
}

impl Lockstep {
    pub fn submit(&mut self, packet: InputPacket, local_checksum: u64) -> LockstepEvent {
        let peer = usize::from(packet.peer);
        if peer >= LOCKSTEP_PEERS
            || packet.tick == 0
            || packet.sequence == 0
            || !valid_lockstep_input(packet.input)
        {
            return LockstepEvent::InvalidPacket;
        }
        if packet.checksum != local_checksum {
            return LockstepEvent::ChecksumMismatch;
        }
        if packet.tick <= self.confirmed_tick {
            return LockstepEvent::Duplicate;
        }
        if self.last_sequence[peer] == Some(packet.sequence)
            || self
                .packets
                .iter()
                .any(|stored| stored.peer == packet.peer && stored.sequence == packet.sequence)
        {
            return LockstepEvent::Duplicate;
        }
        if self
            .packets
            .iter()
            .any(|stored| stored.peer == packet.peer && stored.tick == packet.tick)
        {
            return LockstepEvent::Duplicate;
        }

        let rollback_limit = self.effective_rollback_limit();
        let input_delay = self.effective_input_delay();
        let oldest_tick = self
            .simulated_tick
            .saturating_sub(u64::from(rollback_limit).saturating_sub(1));
        let newest_tick = self
            .simulated_tick
            .saturating_add(u64::from(input_delay))
            .saturating_add(u64::from(rollback_limit));
        if packet.tick < oldest_tick || packet.tick > newest_tick {
            return LockstepEvent::WindowExceeded {
                oldest_tick,
                newest_tick,
            };
        }

        let rollback = packet.tick <= self.simulated_tick;
        self.last_sequence[peer] = Some(
            self.last_sequence[peer]
                .map_or(packet.sequence, |sequence| sequence.max(packet.sequence)),
        );
        let insertion = self
            .packets
            .iter()
            .position(|stored| (stored.tick, stored.peer) > (packet.tick, packet.peer))
            .unwrap_or(self.packets.len());
        self.packets.insert(insertion, packet);
        self.prune_packets();

        if rollback {
            LockstepEvent::NeedsRollback {
                from_tick: packet.tick,
            }
        } else {
            LockstepEvent::Accepted
        }
    }

    pub fn disconnect(&mut self, peer: u8) {
        if peer < 2 {
            let peer_index = usize::from(peer);
            if !self.disconnected[peer_index] {
                self.takeover_start_tick[peer_index] = Some(self.simulated_tick.saturating_add(1));
            }
            self.disconnected[peer_index] = true;
        }
    }

    /// Confirms both peer inputs and checksum through a tick after packet exchange.
    pub fn confirm_through(&mut self, tick: u64, peer_checksums: [u64; 2]) -> LockstepEvent {
        if peer_checksums[0] != peer_checksums[1] {
            return LockstepEvent::ChecksumMismatch;
        }
        if tick < self.confirmed_tick {
            return LockstepEvent::Duplicate;
        }
        if tick > self.simulated_tick
            || ((self.confirmed_tick.saturating_add(1))..=tick).any(|frame_tick| {
                (0..LOCKSTEP_PEERS).any(|peer| {
                    !self.disconnected[peer]
                        && !self.packets.iter().any(|packet| {
                            packet.tick == frame_tick && usize::from(packet.peer) == peer
                        })
                })
            })
        {
            return LockstepEvent::IncompleteInputs { through_tick: tick };
        }
        self.confirmed_tick = tick;
        LockstepEvent::Accepted
    }

    /// Advances the local simulation frontier and retains only the configured
    /// admitted input range.
    pub fn advance_simulation(&mut self, tick: u64) -> bool {
        if tick < self.simulated_tick {
            return false;
        }
        for peer in 0..LOCKSTEP_PEERS {
            if self.disconnected[peer] && self.takeover_start_tick[peer].is_none() {
                self.takeover_start_tick[peer] = Some(self.simulated_tick.saturating_add(1));
            }
        }
        self.simulated_tick = tick;
        self.prune_packets();
        true
    }

    /// Builds the two-peer frame command. Buffered commands remain authoritative
    /// after disconnect, while AI takeover fills missing future commands.
    pub fn input_for_tick(
        &self,
        tick: u64,
        ai_takeover_inputs: [LockstepInput; LOCKSTEP_PEERS],
    ) -> FrameInput {
        let mut pilots = [PilotInput::IDLE; MAX_SHIPS];
        let mut paused = false;
        for peer in 0..LOCKSTEP_PEERS {
            let command = self
                .packets
                .iter()
                .find(|packet| packet.tick == tick && usize::from(packet.peer) == peer)
                .map(|packet| packet.input)
                .unwrap_or_else(|| {
                    let takeover_start_tick = self.takeover_start_tick[peer]
                        .unwrap_or_else(|| self.simulated_tick.saturating_add(1));
                    if self.disconnected[peer] && tick >= takeover_start_tick {
                        ai_takeover_inputs[peer]
                    } else {
                        LockstepInput::NEUTRAL
                    }
                });
            pilots[peer] = command.pilot_input();
            if peer == 0 {
                paused = command.paused;
            }
        }
        FrameInput { pilots, paused }
    }

    /// Returns packets retained within the rollback window, oldest first.
    pub fn packets_since(&self, tick: u64) -> impl Iterator<Item = InputPacket> + '_ {
        self.packets
            .iter()
            .copied()
            .filter(move |packet| packet.tick >= tick)
    }
    pub fn ai_takeover(&self, peer: u8) -> bool {
        peer < 2 && self.disconnected[usize::from(peer)]
    }
    pub fn delayed_tick(&self, local_tick: u64) -> u64 {
        local_tick.saturating_sub(u64::from(self.effective_input_delay()))
    }
    pub fn outgoing_tick(&self, local_tick: u64) -> u64 {
        local_tick.saturating_add(u64::from(self.effective_input_delay()))
    }
    pub fn packet_count(&self) -> usize {
        self.packets.len()
    }

    fn effective_input_delay(&self) -> u8 {
        self.input_delay.min(MAX_INPUT_DELAY)
    }

    fn effective_rollback_limit(&self) -> u8 {
        self.rollback_limit.clamp(1, LOCKSTEP_ROLLBACK_FRAMES as u8)
    }

    fn prune_packets(&mut self) {
        let oldest_tick = self
            .simulated_tick
            .saturating_sub(u64::from(self.effective_rollback_limit()).saturating_sub(1));
        self.packets.retain(|packet| packet.tick >= oldest_tick);
        let max_frames = 2 * usize::from(self.effective_rollback_limit())
            + usize::from(self.effective_input_delay());
        let max_packets = max_frames * LOCKSTEP_PEERS;
        while self.packets.len() > max_packets {
            self.packets.pop_front();
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RollbackSnapshot<T: Copy> {
    pub tick: u64,
    pub state: T,
}

/// Fixed-capacity snapshot ring owned by the host simulation. The caller can
/// store its compact world snapshot type without coupling this crate to ECS internals.
#[derive(Clone, Debug)]
pub struct RollbackSnapshotRing<T: Copy> {
    frames: [Option<RollbackSnapshot<T>>; LOCKSTEP_ROLLBACK_FRAMES],
    len: usize,
    newest_tick: Option<u64>,
}

impl<T: Copy> Default for RollbackSnapshotRing<T> {
    fn default() -> Self {
        Self {
            frames: [None; LOCKSTEP_ROLLBACK_FRAMES],
            len: 0,
            newest_tick: None,
        }
    }
}

impl<T: Copy> RollbackSnapshotRing<T> {
    pub fn store(&mut self, tick: u64, state: T) -> bool {
        if self.newest_tick.is_some_and(|newest| {
            tick < newest && newest.saturating_sub(tick) >= LOCKSTEP_ROLLBACK_FRAMES as u64
        }) {
            return false;
        }
        let slot = (tick % LOCKSTEP_ROLLBACK_FRAMES as u64) as usize;
        if self.frames[slot].is_none() {
            self.len += 1;
        }
        self.frames[slot] = Some(RollbackSnapshot { tick, state });
        self.newest_tick = Some(self.newest_tick.map_or(tick, |newest| newest.max(tick)));
        self.len = self.len.min(LOCKSTEP_ROLLBACK_FRAMES);
        true
    }

    #[must_use]
    pub fn get(&self, tick: u64) -> Option<T> {
        self.frames[(tick % LOCKSTEP_ROLLBACK_FRAMES as u64) as usize]
            .filter(|snapshot| snapshot.tick == tick)
            .map(|snapshot| snapshot.state)
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GhostPoint {
    pub tick: u64,
    pub position: Vec2,
}

pub fn ghost_track(world: &SimWorld, tick: u64) -> Vec<GhostPoint> {
    let mut points = Vec::new();
    world.for_each_ship(|ship| {
        if ship.pilot {
            points.push(GhostPoint {
                tick,
                position: ship.position,
            });
        }
    });
    points
}

fn encode_input(out: &mut Vec<u8>, input: FrameInput) {
    out.push(u8::from(input.paused));
    for pilot in input.pilots {
        match pilot.movement {
            MoveIntent::Hold => {
                out.push(0);
            }
            MoveIntent::Axis(v) => {
                out.push(1);
                put_f32(out, v.x);
                put_f32(out, v.y);
            }
            MoveIntent::Pointer(v) => {
                out.push(2);
                put_f32(out, v.x);
                put_f32(out, v.y);
            }
        }
        out.push(u8::from(pilot.fire) | (u8::from(pilot.overdrive) << 1));
    }
}
fn decode_input(c: &mut Cursor<'_>) -> Result<FrameInput, ReplayError> {
    let paused = match c.u8()? {
        0 => false,
        1 => true,
        _ => return Err(ReplayError::InvalidInput),
    };
    let mut input = FrameInput {
        paused,
        ..FrameInput::IDLE
    };
    for pilot in &mut input.pilots {
        let movement = match c.u8()? {
            0 => MoveIntent::Hold,
            1 => MoveIntent::Axis(Vec2::new(c.f32()?, c.f32()?)),
            2 => MoveIntent::Pointer(Vec2::new(c.f32()?, c.f32()?)),
            _ => return Err(ReplayError::InvalidInput),
        };
        let flags = c.u8()?;
        if flags & !3 != 0 {
            return Err(ReplayError::InvalidInput);
        }
        *pilot = PilotInput {
            movement,
            fire: flags & 1 != 0,
            overdrive: flags & 2 != 0,
        };
    }
    if input.pilots.len() != MAX_SHIPS {
        return Err(ReplayError::InvalidInput);
    }
    Ok(input)
}
fn put_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_u64(v: &mut Vec<u8>, x: u64) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_i32(v: &mut Vec<u8>, x: i32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_f32(v: &mut Vec<u8>, x: f32) {
    put_u32(v, x.to_bits());
}
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ReplayError> {
        let end = self.at.checked_add(n).ok_or(ReplayError::Truncated)?;
        let x = self.bytes.get(self.at..end).ok_or(ReplayError::Truncated)?;
        self.at = end;
        Ok(x)
    }
    fn u8(&mut self) -> Result<u8, ReplayError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, ReplayError> {
        Ok(u16::from_le_bytes(
            self.take(2)?
                .try_into()
                .map_err(|_| ReplayError::Truncated)?,
        ))
    }
    fn u32(&mut self) -> Result<u32, ReplayError> {
        Ok(u32::from_le_bytes(
            self.take(4)?
                .try_into()
                .map_err(|_| ReplayError::Truncated)?,
        ))
    }
    fn u64(&mut self) -> Result<u64, ReplayError> {
        Ok(u64::from_le_bytes(
            self.take(8)?
                .try_into()
                .map_err(|_| ReplayError::Truncated)?,
        ))
    }
    fn i32(&mut self) -> Result<i32, ReplayError> {
        Ok(i32::from_le_bytes(
            self.take(4)?
                .try_into()
                .map_err(|_| ReplayError::Truncated)?,
        ))
    }
    fn f32(&mut self) -> Result<f32, ReplayError> {
        let value = f32::from_bits(self.u32()?);
        if value.is_finite() {
            Ok(value)
        } else {
            Err(ReplayError::InvalidInput)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_v4(replay: &Replay) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.push(DRAFT_CHOICE_VERSION);
        put_u16(&mut out, replay.engine_version);
        out.push(replay.mode);
        put_u16(&mut out, replay.level);
        put_u64(&mut out, replay.seed);
        put_u32(&mut out, replay.frames.len() as u32);
        out.push(replay.setup.squad_size);
        put_u16(&mut out, replay.setup.human_pilot_mask);
        put_u16(&mut out, replay.setup.configured_ship_mask);
        put_u64(&mut out, replay.setup.run_parameter);
        for ship in replay.setup.ships {
            out.extend_from_slice(&[
                ship.primary_weapon,
                ship.support_weapon,
                ship.evolutions,
                ship.personality,
            ]);
        }
        put_u16(&mut out, replay.setup.progression.main_power);
        put_u16(&mut out, replay.setup.progression.main_rate);
        put_u16(&mut out, replay.setup.progression.wing_power);
        put_u16(&mut out, replay.setup.progression.wing_rate);
        let mut previous_tick = 0;
        for frame in &replay.frames {
            put_u64(&mut out, frame.tick - previous_tick);
            previous_tick = frame.tick;
            encode_input(&mut out, frame.input);
            if let Some(hash) = frame.checkpoint {
                out.push(1);
                put_u64(&mut out, hash);
            } else {
                out.push(0);
            }
            out.push(frame.roguelike_choice.unwrap_or(u8::MAX));
        }
        out
    }

    #[test]
    fn binary_round_trip_preserves_sparse_inputs_and_metadata() {
        let mut replay = Replay::new(3, 42, 0x1234);
        replay.record(1, FrameInput::default(), 10).unwrap();
        let changed = FrameInput {
            pilots: [PilotInput {
                movement: MoveIntent::Axis(Vec2::new(0.5, -1.0)),
                fire: false,
                overdrive: true,
            }; MAX_SHIPS],
            paused: false,
        };
        replay.record(2, changed, 11).unwrap();
        replay.record(60, changed, 12).unwrap();
        let encoded = replay.encode();
        assert_eq!(Replay::decode(&encoded).unwrap(), replay);
        assert_eq!(encoded.get(..4), Some(MAGIC.as_slice()));
    }

    #[test]
    fn ssrp_v5_reconstructs_omitted_input_and_encodes_only_present_fields() {
        let mut replay = Replay::new(3, 42, 0x1234);
        let active = FrameInput {
            pilots: [PilotInput {
                movement: MoveIntent::Axis(Vec2::new(0.5, -1.0)),
                fire: true,
                overdrive: true,
            }; MAX_SHIPS],
            paused: false,
        };
        replay.record(60, FrameInput::default(), 0x1234).unwrap();
        replay.record(61, active, 0).unwrap();
        replay.record_with_choice(62, active, 0, Some(3)).unwrap();

        let encoded = replay.try_encode().unwrap();
        assert_eq!(encoded[4], VERSION);
        assert_eq!(Replay::decode(&encoded).unwrap(), replay);

        let mut cursor = Cursor {
            bytes: &encoded,
            at: 4 + 1 + 2 + 1 + 2 + 8 + 4 + 1 + 2 + 2 + 8 + SHIP_SETUP_COUNT * 4 + 2 * 4,
        };
        assert_eq!(cursor.u64().unwrap(), 60);
        assert_eq!(cursor.u8().unwrap(), 0x02);
        assert_eq!(cursor.u64().unwrap(), 0x1234);
        assert_eq!(cursor.u64().unwrap(), 1);
        assert_eq!(cursor.u8().unwrap(), 0x01);
        let decoded_change = decode_input(&mut cursor).unwrap();
        assert_eq!(decoded_change, active);
        assert_eq!(cursor.u64().unwrap(), 1);
        assert_eq!(cursor.u8().unwrap(), 0x04);
        assert_eq!(cursor.u8().unwrap(), 3);
        assert_eq!(cursor.at, encoded.len());

        let legacy_encoding = encode_v4(&replay);
        assert!(encoded.len() < legacy_encoding.len());
    }

    #[test]
    fn ssrp_v4_draft_choice_and_fixed_input_layout_remain_decodable() {
        let mut replay = Replay::new(2, 7, 19);
        let input = FrameInput {
            pilots: [PilotInput {
                movement: MoveIntent::Pointer(Vec2::new(12.5, -3.0)),
                fire: true,
                overdrive: false,
            }; MAX_SHIPS],
            paused: true,
        };
        replay.record_with_choice(61, input, 0, Some(9)).unwrap();
        let bytes = encode_v4(&replay);

        let decoded = Replay::decode(&bytes).unwrap();
        assert_eq!(decoded.frames, replay.frames);
        assert_eq!(decoded.setup, replay.setup);
        assert_eq!(bytes[4], DRAFT_CHOICE_VERSION);
    }

    #[test]
    fn default_recording_has_a_browser_valid_configured_pilot() {
        let replay = Replay::new(0, 1, 9);
        assert_eq!(replay.setup.configured_ship_mask, HUMAN_PILOT_BIT);
        assert!(replay.try_encode().is_ok());
    }

    #[test]
    fn decoder_rejects_setup_masks_or_progression_outside_the_run_contract() {
        let replay = Replay::new(0, 1, 9);
        let mut bytes = replay.try_encode().unwrap();
        bytes[25..27].fill(0);
        assert_eq!(Replay::decode(&bytes), Err(ReplayError::InvalidInput));

        let mut bytes = replay.try_encode().unwrap();
        bytes[75..77].fill(0);
        assert_eq!(Replay::decode(&bytes), Err(ReplayError::InvalidInput));

        let mut bytes = replay.try_encode().unwrap();
        bytes[38] = 0;
        assert_eq!(Replay::decode(&bytes), Err(ReplayError::InvalidInput));
    }

    #[test]
    fn legacy_v2_setup_gets_an_explicit_mask_when_reencoded() {
        let mut legacy = Vec::new();
        legacy.extend_from_slice(MAGIC);
        legacy.push(SETUP_VERSION);
        put_u16(&mut legacy, 1);
        legacy.push(0);
        put_u16(&mut legacy, 37);
        put_u64(&mut legacy, 0x1234);
        put_u32(&mut legacy, 0);
        legacy.push(2);
        for slot in 0..SHIP_SETUP_COUNT {
            let ship = if slot == 1 {
                ReplayShipSetup {
                    primary_weapon: 2,
                    support_weapon: 16,
                    evolutions: 2,
                    personality: 3,
                }
            } else {
                ReplayShipSetup {
                    personality: 0,
                    ..ReplayShipSetup::default()
                }
            };
            legacy.extend_from_slice(&[
                ship.primary_weapon,
                ship.support_weapon,
                ship.evolutions,
                ship.personality,
            ]);
        }

        let decoded = Replay::decode(&legacy).unwrap();
        assert!(!decoded.setup_present);
        assert_eq!(decoded.setup.squad_size, 2);
        assert_eq!(decoded.setup.configured_ship_mask, 0b11);
        assert_eq!(decoded.setup.ships[0].personality, u8::MAX);
        assert_eq!(decoded.setup.ships[1].support_weapon, 16);
        assert!(decoded.try_encode().is_ok());
    }

    #[test]
    fn decoder_rejects_corruption_truncation_and_non_finite_inputs() {
        assert_eq!(Replay::decode(b"nope"), Err(ReplayError::BadMagic));
        let mut replay = Replay::new(0, 1, 2);
        replay.record(1, FrameInput::default(), 0).unwrap();
        let mut bytes = replay.encode();
        bytes.pop();
        assert_eq!(Replay::decode(&bytes), Err(ReplayError::Truncated));
    }

    #[test]
    fn recordings_reject_zero_ticks_non_finite_input_and_invalid_metadata() {
        let mut replay = Replay::new(0, 1, 2);
        assert_eq!(
            replay.record(0, FrameInput::default(), 0),
            Err(ReplayError::InvalidInput)
        );
        let invalid = FrameInput {
            pilots: [PilotInput {
                movement: MoveIntent::Axis(Vec2::new(f32::NAN, 0.0)),
                fire: false,
                overdrive: false,
            }; MAX_SHIPS],
            paused: false,
        };
        assert_eq!(replay.record(1, invalid, 0), Err(ReplayError::InvalidInput));
        replay.setup.squad_size = 0;
        assert_eq!(replay.try_encode(), Err(ReplayError::InvalidInput));
    }

    #[test]
    fn decoder_rejects_duplicate_frame_ticks() {
        let mut replay = Replay::new(0, 1, 2);
        replay.record(60, FrameInput::default(), 0).unwrap();
        let changed = FrameInput {
            pilots: [PilotInput {
                movement: MoveIntent::Axis(Vec2::new(0.5, 0.0)),
                fire: false,
                overdrive: false,
            }; MAX_SHIPS],
            paused: false,
        };
        replay.record(61, changed, 0).unwrap();
        let mut bytes = replay.encode();
        let frame_start = 4 + 1 + 2 + 1 + 2 + 8 + 4 + 1 + 2 + 2 + 8 + SHIP_SETUP_COUNT * 4 + 2 * 4;
        let second_delta = frame_start + 8 + 1 + 8;
        bytes[second_delta..second_delta + 8].fill(0);

        assert_eq!(Replay::decode(&bytes), Err(ReplayError::InvalidInput));
    }

    #[test]
    fn lockstep_checks_order_checksum_rollback_and_disconnect_takeover() {
        let mut sync = Lockstep::default();
        assert_eq!(sync.delayed_tick(10), 7);
        assert_eq!(sync.outgoing_tick(10), 13);
        let command = LockstepInput {
            movement: LockstepMovement::Axis { x: i16::MAX, y: 0 },
            fire: true,
            overdrive: false,
            paused: false,
        };
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 1,
                    tick: 1,
                    sequence: 1,
                    checksum: 7,
                    input: command,
                },
                7
            ),
            LockstepEvent::Accepted
        );
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 1,
                    tick: 2,
                    sequence: 1,
                    checksum: 7,
                    input: LockstepInput::NEUTRAL,
                },
                7
            ),
            LockstepEvent::Duplicate
        );
        let retry = InputPacket {
            peer: 1,
            tick: 2,
            sequence: 2,
            checksum: 8,
            input: command,
        };
        assert_eq!(sync.submit(retry, 7), LockstepEvent::ChecksumMismatch);
        assert_eq!(
            sync.submit(
                InputPacket {
                    checksum: 7,
                    ..retry
                },
                7
            ),
            LockstepEvent::Accepted
        );
        for tick in 1..=2 {
            assert_eq!(
                sync.submit(
                    InputPacket {
                        peer: 0,
                        tick,
                        sequence: tick as u32,
                        checksum: 7,
                        input: LockstepInput::NEUTRAL,
                    },
                    7
                ),
                LockstepEvent::Accepted
            );
        }
        assert!(sync.advance_simulation(5));
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 0,
                    tick: 3,
                    sequence: 3,
                    checksum: 7,
                    input: command,
                },
                7
            ),
            LockstepEvent::NeedsRollback { from_tick: 3 }
        );
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 0,
                    tick: 30,
                    sequence: 4,
                    checksum: 7,
                    input: command,
                },
                7
            ),
            LockstepEvent::WindowExceeded {
                oldest_tick: 0,
                newest_tick: 20,
            }
        );
        assert_eq!(
            sync.confirm_through(2, [10, 11]),
            LockstepEvent::ChecksumMismatch
        );
        assert_eq!(sync.confirm_through(2, [10, 10]), LockstepEvent::Accepted);
        assert_eq!(sync.packets_since(1).count(), 5);
        let takeover = LockstepInput {
            movement: LockstepMovement::Axis { x: 0, y: i16::MAX },
            fire: false,
            overdrive: true,
            paused: false,
        };
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 1,
                    tick: 4,
                    sequence: 3,
                    checksum: 7,
                    input: takeover,
                },
                7
            ),
            LockstepEvent::NeedsRollback { from_tick: 4 }
        );
        sync.disconnect(1);
        assert!(sync.ai_takeover(1));
        let historical = sync.input_for_tick(3, [LockstepInput::NEUTRAL, takeover]);
        assert_eq!(historical.pilots[1].movement, MoveIntent::Hold);
        assert!(matches!(historical.pilots[0].movement, MoveIntent::Axis(v) if v.x > 0.99));
        let buffered = sync.input_for_tick(4, [LockstepInput::NEUTRAL; LOCKSTEP_PEERS]);
        assert!(matches!(buffered.pilots[1].movement, MoveIntent::Axis(v) if v.y > 0.99));
        assert!(buffered.pilots[1].overdrive);
        let future = sync.input_for_tick(6, [LockstepInput::NEUTRAL, takeover]);
        assert!(matches!(future.pilots[1].movement, MoveIntent::Axis(v) if v.y > 0.99));
        assert!(future.pilots[1].overdrive);
    }

    #[test]
    fn lockstep_rollback_replays_a_disconnected_peers_ai_input() {
        let mut sync = Lockstep::default();
        assert!(sync.advance_simulation(5));
        sync.disconnect(1);

        let takeover = LockstepInput {
            movement: LockstepMovement::Axis { x: 0, y: i16::MAX },
            fire: true,
            overdrive: true,
            paused: false,
        };
        let ai_inputs = [LockstepInput::NEUTRAL, takeover];
        let predicted = sync.input_for_tick(6, ai_inputs);
        assert!(matches!(
            predicted.pilots[1].movement,
            MoveIntent::Axis(vector) if vector.y > 0.99
        ));
        assert!(predicted.pilots[1].fire);
        assert!(predicted.pilots[1].overdrive);

        assert!(sync.advance_simulation(7));
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 0,
                    tick: 5,
                    sequence: 1,
                    checksum: 42,
                    input: LockstepInput::NEUTRAL,
                },
                42
            ),
            LockstepEvent::NeedsRollback { from_tick: 5 }
        );

        assert_eq!(sync.input_for_tick(6, ai_inputs), predicted);
    }

    #[test]
    fn lockstep_does_not_confirm_a_tick_without_both_peer_inputs() {
        let mut sync = Lockstep::default();
        assert!(sync.advance_simulation(1));
        assert_eq!(
            sync.confirm_through(1, [99, 99]),
            LockstepEvent::IncompleteInputs { through_tick: 1 }
        );
        for peer in 0..LOCKSTEP_PEERS as u8 {
            assert_eq!(
                sync.submit(
                    InputPacket {
                        peer,
                        tick: 1,
                        sequence: 1,
                        checksum: 99,
                        input: LockstepInput::NEUTRAL,
                    },
                    99
                ),
                LockstepEvent::NeedsRollback { from_tick: 1 }
            );
        }
        assert_eq!(sync.confirm_through(1, [99, 99]), LockstepEvent::Accepted);
    }

    #[test]
    fn lockstep_retains_the_complete_admitted_packet_range() {
        let mut sync = Lockstep {
            input_delay: 12,
            ..Lockstep::default()
        };
        sync.advance_simulation(100);
        let oldest_tick = 89;
        let newest_tick = 124;
        for tick in oldest_tick..=newest_tick {
            for peer in 0..LOCKSTEP_PEERS as u8 {
                let event = sync.submit(
                    InputPacket {
                        peer,
                        tick,
                        sequence: tick as u32,
                        checksum: 1,
                        input: LockstepInput::NEUTRAL,
                    },
                    1,
                );
                let expected = if tick <= 100 {
                    LockstepEvent::NeedsRollback { from_tick: tick }
                } else {
                    LockstepEvent::Accepted
                };
                assert_eq!(event, expected);
            }
        }
        let expected_ticks = 2 * usize::from(sync.effective_rollback_limit())
            + usize::from(sync.effective_input_delay());
        assert_eq!(sync.packet_count(), expected_ticks * LOCKSTEP_PEERS);
        assert_eq!(
            sync.packets_since(oldest_tick).count(),
            expected_ticks * LOCKSTEP_PEERS
        );
        assert_eq!(sync.packets_since(newest_tick).count(), LOCKSTEP_PEERS);
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 0,
                    tick: oldest_tick - 1,
                    sequence: 200,
                    checksum: 1,
                    input: LockstepInput::NEUTRAL,
                },
                1
            ),
            LockstepEvent::WindowExceeded {
                oldest_tick,
                newest_tick,
            }
        );
    }

    #[test]
    fn lockstep_rejects_axis_packets_outside_the_unit_circle() {
        let invalid_packet = InputPacket {
            peer: 0,
            tick: 1,
            sequence: 1,
            checksum: 1,
            input: LockstepInput {
                movement: LockstepMovement::Axis {
                    x: i16::MAX,
                    y: i16::MAX,
                },
                fire: false,
                overdrive: false,
                paused: false,
            },
        };
        assert_eq!(
            InputPacket::decode(&invalid_packet.encode()),
            Err(ReplayError::InvalidInput)
        );
        let mut lockstep = Lockstep::default();
        assert_eq!(
            lockstep.submit(invalid_packet, 1),
            LockstepEvent::InvalidPacket
        );

        let rounded_unit_vector = LockstepInput::from_pilot(
            PilotInput {
                movement: MoveIntent::Axis(Vec2::new(1.0, 1.0)),
                fire: false,
                overdrive: false,
            },
            false,
        )
        .unwrap();
        assert!(valid_lockstep_input(rounded_unit_vector));
    }

    #[test]
    fn delayed_packet_with_lower_sequence_can_reach_rollback_window() {
        let mut sync = Lockstep::default();
        assert!(sync.advance_simulation(5));
        for (tick, sequence) in [(5, 5), (4, 4)] {
            assert_eq!(
                sync.submit(
                    InputPacket {
                        peer: 0,
                        tick,
                        sequence,
                        checksum: 3,
                        input: LockstepInput::NEUTRAL,
                    },
                    3
                ),
                LockstepEvent::NeedsRollback { from_tick: tick }
            );
        }
        assert_eq!(sync.packet_count(), 2);
    }

    #[test]
    fn invalid_checksum_does_not_consume_sequence_or_input_tick() {
        let mut sync = Lockstep::default();
        let packet = InputPacket {
            peer: 0,
            tick: 1,
            sequence: 9,
            checksum: 20,
            input: LockstepInput::NEUTRAL,
        };
        assert_eq!(sync.submit(packet, 21), LockstepEvent::ChecksumMismatch);
        assert_eq!(sync.packet_count(), 0);
        assert_eq!(
            sync.submit(packet, 20),
            LockstepEvent::Accepted,
            "a packet rejected for checksum can be retried with the same sequence"
        );
    }

    #[test]
    fn rollback_snapshot_ring_is_fixed_to_twelve_frames() {
        let mut ring = RollbackSnapshotRing::default();
        assert!(ring.is_empty());
        for tick in 0..20 {
            assert!(ring.store(tick, tick * 10));
        }
        assert_eq!(ring.len(), LOCKSTEP_ROLLBACK_FRAMES);
        assert_eq!(ring.get(7), None);
        assert_eq!(ring.get(8), Some(80));
        assert_eq!(ring.get(19), Some(190));
        assert!(!ring.store(7, 70));
    }

    #[test]
    fn lockstep_payload_quantizes_inputs_and_rejects_non_finite_values() {
        let command = LockstepInput::from_pilot(
            PilotInput {
                movement: MoveIntent::Pointer(Vec2::new(12.345, 45.678)),
                fire: true,
                overdrive: true,
            },
            false,
        )
        .unwrap();
        let decoded = command.pilot_input();
        let MoveIntent::Pointer(point) = decoded.movement else {
            panic!("pointer movement should remain a pointer command");
        };
        assert!((point.x - 12.345).abs() < 0.003);
        assert!((point.y - 45.678).abs() < 0.003);
        assert!(decoded.fire && decoded.overdrive);
        let bounded = LockstepInput::from_pilot(
            PilotInput {
                movement: MoveIntent::Axis(Vec2::splat(f32::MAX)),
                fire: false,
                overdrive: false,
            },
            false,
        )
        .unwrap();
        assert!(matches!(
            bounded.movement,
            LockstepMovement::Axis { x, y } if x == y && x > 23_000
        ));
        assert!(LockstepInput::from_pilot(
            PilotInput {
                movement: MoveIntent::Axis(Vec2::new(f32::NAN, 0.0)),
                fire: false,
                overdrive: false,
            },
            false,
        )
        .is_none());

        let packet = InputPacket {
            peer: 1,
            tick: 123,
            sequence: 8,
            checksum: 0xAABB_CCDD,
            input: command,
        };
        assert_eq!(InputPacket::decode(&packet.encode()), Ok(packet));
        assert_eq!(
            InputPacket::decode(&packet.encode()[..5]),
            Err(ReplayError::Truncated)
        );
    }

    #[test]
    fn replay_reports_first_divergent_checkpoint() {
        let mut replay = Replay::new(0, 1, 1);
        let mut world = SimWorld::new(1);
        for tick in 1..=60 {
            world.step(FrameInput::default());
            replay
                .record(tick, FrameInput::default(), world.state_hash())
                .unwrap();
        }
        let mut other = SimWorld::new(1);
        replay.verify(&mut other).unwrap();
        replay.frames.last_mut().unwrap().checkpoint = Some(0);
        assert!(matches!(
            replay.verify(&mut SimWorld::new(1)),
            Err(ReplayError::ChecksumMismatch { tick: 60, .. })
        ));
    }
}
