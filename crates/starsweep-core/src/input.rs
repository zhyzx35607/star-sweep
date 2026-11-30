use crate::{Vec2, MAX_SHIPS};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MoveIntent {
    #[default]
    Hold,
    Axis(Vec2),
    Pointer(Vec2),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PilotInput {
    pub movement: MoveIntent,
    pub fire: bool,
    pub overdrive: bool,
}

impl PilotInput {
    pub const IDLE: Self = Self {
        movement: MoveIntent::Hold,
        fire: false,
        overdrive: false,
    };
}

impl Default for PilotInput {
    fn default() -> Self {
        Self {
            fire: true,
            ..Self::IDLE
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInput {
    pub pilots: [PilotInput; MAX_SHIPS],
    pub paused: bool,
}

impl FrameInput {
    pub const IDLE: Self = Self {
        pilots: [PilotInput::IDLE; MAX_SHIPS],
        paused: false,
    };
}

impl Default for FrameInput {
    fn default() -> Self {
        Self {
            pilots: [PilotInput::default(); MAX_SHIPS],
            paused: false,
        }
    }
}
