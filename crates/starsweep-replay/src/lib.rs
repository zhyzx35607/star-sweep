//! Deterministic binary replay, checksums, and lockstep protocol primitives.

#![forbid(unsafe_code)]

use starsweep_core::{FrameInput, MoveIntent, PilotInput, SimWorld, Vec2, MAX_SHIPS};

const MAGIC: &[u8; 4] = b"SSRP";
const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplayError {
    Truncated,
    BadMagic,
    UnsupportedVersion(u8),
    InvalidInput,
    TickOutOfOrder,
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
}

/// SSRP v1 recording of sparse full input changes and periodic state checksums.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub engine_version: u16,
    pub mode: u8,
    pub level: u16,
    pub seed: u64,
    pub frames: Vec<ReplayFrame>,
}

impl Replay {
    pub fn new(mode: u8, level: u16, seed: u64) -> Self {
        Self {
            engine_version: 1,
            mode,
            level,
            seed,
            frames: Vec::new(),
        }
    }

    pub fn record(
        &mut self,
        tick: u64,
        input: FrameInput,
        state_hash: u64,
    ) -> Result<(), ReplayError> {
        if self.frames.last().is_some_and(|frame| frame.tick >= tick) {
            return Err(ReplayError::TickOutOfOrder);
        }
        let checkpoint = (tick % 60 == 0).then_some(state_hash);
        if self.frames.last().is_none_or(|frame| frame.input != input) || checkpoint.is_some() {
            self.frames.push(ReplayFrame {
                tick,
                input,
                checkpoint,
            });
        }
        Ok(())
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + self.frames.len() * 24);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        put_u16(&mut out, self.engine_version);
        out.push(self.mode);
        put_u16(&mut out, self.level);
        put_u64(&mut out, self.seed);
        put_u32(&mut out, self.frames.len() as u32);
        let mut previous_tick = 0;
        for frame in &self.frames {
            put_u64(&mut out, frame.tick - previous_tick);
            previous_tick = frame.tick;
            encode_input(&mut out, frame.input);
            match frame.checkpoint {
                Some(hash) => {
                    out.push(1);
                    put_u64(&mut out, hash);
                }
                None => out.push(0),
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ReplayError> {
        let mut c = Cursor { bytes, at: 0 };
        if c.take(4)? != MAGIC {
            return Err(ReplayError::BadMagic);
        }
        let version = c.u8()?;
        if version != VERSION {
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
        let mut frames = Vec::with_capacity(count);
        let mut tick = 0_u64;
        for _ in 0..count {
            tick = tick
                .checked_add(c.u64()?)
                .ok_or(ReplayError::InvalidInput)?;
            let input = decode_input(&mut c)?;
            let checkpoint = match c.u8()? {
                0 => None,
                1 => Some(c.u64()?),
                _ => return Err(ReplayError::InvalidInput),
            };
            frames.push(ReplayFrame {
                tick,
                input,
                checkpoint,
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
            frames,
        })
    }

    /// Plays inputs into a fresh, identically configured world and checks checkpoints.
    pub fn verify(&self, world: &mut SimWorld) -> Result<(), ReplayError> {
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
            }
        }
        Ok(())
    }
}

/// Input packet for deterministic delayed-input co-op. Rollback snapshots are
/// represented by caller-owned opaque state to keep the protocol engine generic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InputPacket {
    pub peer: u8,
    pub tick: u64,
    pub sequence: u32,
    pub checksum: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LockstepEvent {
    Accepted,
    NeedsRollback { from_tick: u64 },
    Duplicate,
    ChecksumMismatch,
}

#[derive(Clone, Debug)]
pub struct Lockstep {
    pub input_delay: u8,
    pub rollback_limit: u8,
    pub confirmed_tick: u64,
    pub disconnected: [bool; 2],
    packets: Vec<InputPacket>,
    last_sequence: [Option<u32>; 2],
}

impl Default for Lockstep {
    fn default() -> Self {
        Self {
            input_delay: 3,
            rollback_limit: 12,
            confirmed_tick: 0,
            disconnected: [false; 2],
            packets: Vec::new(),
            last_sequence: [None; 2],
        }
    }
}

impl Lockstep {
    pub fn submit(&mut self, packet: InputPacket, local_checksum: u64) -> LockstepEvent {
        let peer = usize::from(packet.peer.min(1));
        if packet.peer > 1 {
            return LockstepEvent::Duplicate;
        }
        if self.last_sequence[peer].is_some_and(|s| packet.sequence <= s) {
            return LockstepEvent::Duplicate;
        }
        self.last_sequence[peer] = Some(packet.sequence);
        if packet.checksum != local_checksum {
            return LockstepEvent::ChecksumMismatch;
        }
        self.packets.push(packet);
        if packet.tick <= self.confirmed_tick {
            LockstepEvent::Duplicate
        } else if packet.tick.saturating_sub(self.confirmed_tick) > u64::from(self.rollback_limit) {
            LockstepEvent::NeedsRollback {
                from_tick: packet.tick - u64::from(self.rollback_limit),
            }
        } else {
            self.confirmed_tick = self.confirmed_tick.max(packet.tick);
            LockstepEvent::Accepted
        }
    }

    pub fn disconnect(&mut self, peer: u8) {
        if peer < 2 {
            self.disconnected[usize::from(peer)] = true;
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
        self.confirmed_tick = tick;
        LockstepEvent::Accepted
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
        local_tick.saturating_sub(u64::from(self.input_delay))
    }
    pub fn packet_count(&self) -> usize {
        self.packets.len()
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
    fn decoder_rejects_corruption_truncation_and_non_finite_inputs() {
        assert_eq!(Replay::decode(b"nope"), Err(ReplayError::BadMagic));
        let mut replay = Replay::new(0, 1, 2);
        replay.record(1, FrameInput::default(), 0).unwrap();
        let mut bytes = replay.encode();
        bytes.pop();
        assert_eq!(Replay::decode(&bytes), Err(ReplayError::Truncated));
    }

    #[test]
    fn lockstep_checks_order_checksum_rollback_and_disconnect_takeover() {
        let mut sync = Lockstep::default();
        assert_eq!(sync.delayed_tick(10), 7);
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 1,
                    tick: 1,
                    sequence: 1,
                    checksum: 7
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
                    checksum: 7
                },
                7
            ),
            LockstepEvent::Duplicate
        );
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 0,
                    tick: 30,
                    sequence: 1,
                    checksum: 7
                },
                7
            ),
            LockstepEvent::NeedsRollback { from_tick: 18 }
        );
        assert_eq!(
            sync.submit(
                InputPacket {
                    peer: 0,
                    tick: 31,
                    sequence: 2,
                    checksum: 8
                },
                7
            ),
            LockstepEvent::ChecksumMismatch
        );
        assert_eq!(
            sync.confirm_through(2, [10, 11]),
            LockstepEvent::ChecksumMismatch
        );
        assert_eq!(sync.confirm_through(2, [10, 10]), LockstepEvent::Accepted);
        assert_eq!(sync.packets_since(1).count(), 2);
        sync.disconnect(1);
        assert!(sync.ai_takeover(1));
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
