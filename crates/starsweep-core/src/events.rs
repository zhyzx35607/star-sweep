use crate::Vec2;

pub const MAX_FX_EVENTS: usize = 256;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxKind {
    Fire,
    Hit,
    Critical,
    Destruction,
    Graze,
    Overdrive,
    ShieldBreak,
    ShipHit,
    Stagger,
    Reaction,
    VirusWarning,
    VirusAbility,
    VirusDash,
    VirusTeleport,
    Vulnerability,
    VirusDeath,
    BossIntro,
    BossTelegraph,
    BossCast,
    BossPhaseChanged,
    BossPartBroken,
    BossBreak,
    BossFinisher,
    BossSynergy,
    BossOrbConverted,
    RicochetArc,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxEvent {
    pub kind: FxKind,
    pub position: Vec2,
    pub magnitude: f32,
    pub variant: u8,
    /// Zero-based `WeaponId` for weapon-fire events, or `u8::MAX` otherwise.
    pub weapon_id: u8,
}

impl FxEvent {
    const EMPTY: Self = Self {
        kind: FxKind::Fire,
        position: Vec2::ZERO,
        magnitude: 0.0,
        variant: 0,
        weapon_id: u8::MAX,
    };
}

#[derive(Clone)]
pub(crate) struct FxBuffer {
    events: [FxEvent; MAX_FX_EVENTS],
    len: usize,
    enabled: bool,
}

impl FxBuffer {
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            events: [FxEvent::EMPTY; MAX_FX_EVENTS],
            len: 0,
            enabled,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }

    pub(crate) fn push(&mut self, kind: FxKind, position: Vec2, magnitude: f32, variant: u8) {
        if self.enabled && self.len < MAX_FX_EVENTS {
            self.events[self.len] = FxEvent {
                kind,
                position,
                magnitude,
                variant,
                weapon_id: u8::MAX,
            };
            self.len += 1;
        }
    }

    pub(crate) fn push_weapon_fire(
        &mut self,
        position: Vec2,
        magnitude: f32,
        ship_slot: u8,
        weapon_id: u8,
    ) {
        if self.enabled && self.len < MAX_FX_EVENTS {
            self.events[self.len] = FxEvent {
                kind: FxKind::Fire,
                position,
                magnitude,
                variant: ship_slot,
                weapon_id,
            };
            self.len += 1;
        }
    }

    pub(crate) fn as_slice(&self) -> &[FxEvent] {
        &self.events[..self.len]
    }
}

#[cfg(test)]
mod tests {
    use super::{FxBuffer, FxKind, MAX_FX_EVENTS};
    use crate::Vec2;

    #[test]
    fn event_buffer_bounds_a_burst_and_resets_each_tick() {
        let mut buffer = FxBuffer::new(true);
        for index in 0..MAX_FX_EVENTS + 17 {
            buffer.push(FxKind::Hit, Vec2::ZERO, index as f32, 0);
        }
        let events = buffer.as_slice();
        assert_eq!(events.len(), MAX_FX_EVENTS);
        assert_eq!(
            events[MAX_FX_EVENTS - 1].magnitude,
            (MAX_FX_EVENTS - 1) as f32
        );
        buffer.clear();
        assert!(buffer.as_slice().is_empty());
        buffer.push(FxKind::Destruction, Vec2::new(33.0, 80.0), 2.0, 0);
        assert_eq!(buffer.as_slice()[0].kind, FxKind::Destruction);
    }

    #[test]
    fn headless_mode_has_no_presentation_events() {
        let mut buffer = FxBuffer::new(false);
        buffer.push(FxKind::Fire, Vec2::ZERO, 1.0, 0);
        assert!(buffer.as_slice().is_empty());
    }

    #[test]
    fn weapon_fire_metadata_preserves_ship_variant_and_weapon_identity() {
        let mut buffer = FxBuffer::new(true);
        buffer.push_weapon_fire(Vec2::new(80.0, 120.0), 12.0, 4, 15);
        let event = buffer.as_slice()[0];
        assert_eq!(event.kind, FxKind::Fire);
        assert_eq!(event.variant, 4);
        assert_eq!(event.weapon_id, 15);

        buffer.push(FxKind::Hit, Vec2::ZERO, 1.0, 9);
        assert_eq!(buffer.as_slice()[1].weapon_id, u8::MAX);
    }
}
