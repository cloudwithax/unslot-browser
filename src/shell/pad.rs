//! The gamepads: their buttons as [`Btn`]s, their sticks as numbers.

use crate::config::{ControlsConfig, StickRole};
use sdl2::controller::{Axis, Button, GameController};
use slot_input::Btn;
use std::time::{Duration, Instant};

/// The longest rumble a page may ask for.
const MAX_RUMBLE_MS: f64 = 5000.0;

/// The pads plugged in and what is held on them.
pub(super) struct Pads {
    controllers: sdl2::GameControllerSubsystem,
    open: Vec<GameController>,
    /// Left x, left y, right x, right y, each -1 to 1.
    sticks: [f32; 4],
    /// Up, down, left, right.
    dpad: [bool; 4],
    /// L2 and R2, past their threshold.
    triggers: [bool; 2],
}

/// A direction and how far, each axis -1 to 1.
pub(super) type Push = (f32, f32);

impl Pads {
    pub(super) fn new(sdl: &sdl2::Sdl) -> Result<Self, String> {
        let controllers = sdl.game_controller()?;
        let joysticks = controllers.num_joysticks().map_err(|e| e.to_string())?;
        let open = (0..joysticks)
            .filter(|&id| controllers.is_game_controller(id))
            .filter_map(|id| controllers.open(id).ok())
            .collect();
        Ok(Self {
            controllers,
            open,
            sticks: [0.0; 4],
            dpad: [false; 4],
            triggers: [false; 2],
        })
    }

    /// The pads open now, as an instance id and a name.
    pub(super) fn names(&self) -> impl Iterator<Item = (u32, String)> {
        self.open.iter().map(|c| (c.instance_id(), c.name()))
    }

    /// Open the pad SDL calls `which`; its instance id and name.
    pub(super) fn connect(&mut self, which: u32) -> Option<(u32, String)> {
        let controller = self
            .controllers
            .open(which)
            .inspect_err(|e| log::warn!("pad {which} did not open: {e}"))
            .ok()?;
        let found = (controller.instance_id(), controller.name());
        // A pad open since the start is announced once more by SDL.
        if self.open.iter().any(|c| c.instance_id() == found.0) {
            return None;
        }
        self.open.push(controller);
        Some(found)
    }

    pub(super) fn disconnect(&mut self, instance: u32) {
        self.open.retain(|c| c.instance_id() != instance);
        self.sticks = [0.0; 4];
        self.dpad = [false; 4];
        self.triggers = [false; 2];
    }

    /// Note a button; the [`Btn`] it is here.
    pub(super) fn button(&mut self, button: Button, down: bool, swap: bool) -> Option<Btn> {
        let btn = btn_of(button, swap)?;
        if let Some(at) = [Btn::Up, Btn::Down, Btn::Left, Btn::Right]
            .iter()
            .position(|&b| b == btn)
        {
            self.dpad[at] = down;
        }
        Some(btn)
    }

    /// Note an axis; the trigger it pressed, if it pressed one.
    pub(super) fn axis(&mut self, axis: Axis, value: i16, config: &ControlsConfig) -> Option<Btn> {
        let value = (value as f32 / 32767.0).max(-1.0);
        let (at, btn) = match axis {
            Axis::LeftX => return self.stick(0, value),
            Axis::LeftY => return self.stick(1, value),
            Axis::RightX => return self.stick(2, value),
            Axis::RightY => return self.stick(3, value),
            Axis::TriggerLeft => (0, Btn::L2),
            Axis::TriggerRight => (1, Btn::R2),
        };
        let down = value >= config.trigger_threshold;
        let pressed = down && !self.triggers[at];
        self.triggers[at] = down;
        pressed.then_some(btn)
    }

    fn stick(&mut self, at: usize, value: f32) -> Option<Btn> {
        self.sticks[at] = value;
        None
    }

    /// The D-pad's push: whole steps, so a held diagonal keeps both its axes.
    fn dpad(&self) -> Push {
        let [up, down, left, right] = self.dpad.map(|held| held as i8 as f32);
        (right - left, down - up)
    }

    /// The sum of everything the config gives `role`.
    pub(super) fn push(&self, role: StickRole, config: &ControlsConfig) -> Push {
        let [lx, ly, rx, ry] = self.sticks;
        let curve = |at| cursor_curve(at, config.deadzone, config.cursor_curve);
        let mut sum = (0.0, 0.0);
        for (is, (x, y)) in [
            (config.dpad, self.dpad()),
            (config.left_stick, curve((lx, ly))),
            (config.right_stick, curve((rx, ry))),
        ] {
            if is == role {
                sum = (sum.0 + x, sum.1 + y);
            }
        }
        (sum.0.clamp(-1.0, 1.0), sum.1.clamp(-1.0, 1.0))
    }

    /// The way the D-pad or the left stick is held, for a list.
    pub(super) fn direction(&self, threshold: f32) -> Option<Btn> {
        let (x, y) = match self.dpad() {
            (0.0, 0.0) => (self.sticks[0], self.sticks[1]),
            held => held,
        };
        if x.abs().max(y.abs()) < threshold {
            return None;
        }
        Some(match x.abs() > y.abs() {
            true if x < 0.0 => Btn::Left,
            true => Btn::Right,
            false if y < 0.0 => Btn::Up,
            false => Btn::Down,
        })
    }

    /// Play or stop a rumble on the pad with this instance id.
    pub(super) fn rumble(&mut self, instance: u32, strong: f64, weak: f64, ms: f64) -> bool {
        let Some(pad) = self.open.iter_mut().find(|c| c.instance_id() == instance) else {
            return false;
        };
        let ms = ms.clamp(0.0, MAX_RUMBLE_MS) as u32;
        pad.set_rumble(magnitude(strong), magnitude(weak), ms)
            .is_ok()
    }
}

fn magnitude(m: f64) -> u16 {
    (m.clamp(0.0, 1.0) * u16::MAX as f64).round() as u16
}

fn btn_of(button: Button, swap: bool) -> Option<Btn> {
    Some(match (button, swap) {
        (Button::A, false) | (Button::B, true) => Btn::A,
        (Button::B, false) | (Button::A, true) => Btn::B,
        (Button::X, false) | (Button::Y, true) => Btn::X,
        (Button::Y, false) | (Button::X, true) => Btn::Y,
        (Button::Back, _) => Btn::Select,
        (Button::Start, _) => Btn::Start,
        (Button::Guide, _) => Btn::Menu,
        (Button::LeftShoulder, _) => Btn::L1,
        (Button::RightShoulder, _) => Btn::R1,
        (Button::LeftStick, _) => Btn::L3,
        (Button::RightStick, _) => Btn::R3,
        (Button::DPadUp, _) => Btn::Up,
        (Button::DPadDown, _) => Btn::Down,
        (Button::DPadLeft, _) => Btn::Left,
        (Button::DPadRight, _) => Btn::Right,
        _ => return None,
    })
}

/// How hard a stick at `(x, y)` pushes the pointer: nothing inside the
/// deadzone, then a curve that keeps small pushes slow.
fn cursor_curve((x, y): Push, deadzone: f32, exponent: f32) -> Push {
    let length = x.hypot(y);
    if length <= deadzone {
        return (0.0, 0.0);
    }
    let t = ((length - deadzone) / (1.0 - deadzone)).min(1.0);
    let scale = t.powf(exponent) / length;
    (x * scale, y * scale)
}

/// Repeats a held direction: once on the press, again after a wait, then at a
/// steady beat.
#[derive(Default)]
pub(super) struct Repeat {
    held: Option<(Btn, Instant)>,
}

impl Repeat {
    /// The press due at `now` for what is held.
    pub(super) fn tick(
        &mut self,
        held: Option<Btn>,
        now: Instant,
        config: &ControlsConfig,
    ) -> Option<Btn> {
        let Some(btn) = held else {
            self.held = None;
            return None;
        };
        let next = match self.held {
            Some((last, due)) if last == btn => {
                if now < due {
                    return None;
                }
                now + Duration::from_millis(config.nav_repeat_ms)
            }
            _ => now + Duration::from_millis(config.nav_initial_delay_ms),
        };
        self.held = Some((btn, next));
        Some(btn)
    }

    /// Swallow what is held until it is let go: the press that opened a
    /// screen must not also move in it.
    pub(super) fn swallow(&mut self, held: Option<Btn>, now: Instant) {
        self.held = held.map(|btn| (btn, now + Duration::from_secs(3600)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_still_in_the_deadzone_and_full_at_the_rim() {
        assert_eq!(cursor_curve((0.1, 0.1), 0.25, 2.0), (0.0, 0.0));
        let (x, y) = cursor_curve((1.0, 0.0), 0.25, 2.0);
        assert!((x - 1.0).abs() < 1e-6 && y == 0.0);
        let (half, _) = cursor_curve((0.625, 0.0), 0.25, 2.0);
        assert!((half - 0.25).abs() < 1e-6);
    }

    #[test]
    fn swapped_faces_trade_a_for_b_and_x_for_y() {
        assert_eq!(btn_of(Button::A, false), Some(Btn::A));
        assert_eq!(btn_of(Button::A, true), Some(Btn::B));
        assert_eq!(btn_of(Button::X, true), Some(Btn::Y));
        assert_eq!(btn_of(Button::Start, true), Some(Btn::Start));
    }

    #[test]
    fn a_held_direction_waits_then_repeats() {
        let config = ControlsConfig::default();
        let mut repeat = Repeat::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let held = Some(Btn::Down);
        assert_eq!(repeat.tick(held, at(0), &config), held);
        assert_eq!(repeat.tick(held, at(349), &config), None);
        assert_eq!(repeat.tick(held, at(350), &config), held);
        assert_eq!(repeat.tick(held, at(489), &config), None);
        assert_eq!(repeat.tick(held, at(490), &config), held);
        assert_eq!(repeat.tick(None, at(500), &config), None);
        assert_eq!(repeat.tick(held, at(510), &config), held);
    }

    #[test]
    fn a_swallowed_direction_waits_for_its_release() {
        let config = ControlsConfig::default();
        let mut repeat = Repeat::default();
        let now = Instant::now();
        let held = Some(Btn::Left);
        repeat.swallow(held, now);
        assert_eq!(
            repeat.tick(held, now + Duration::from_secs(2), &config),
            None
        );
        assert_eq!(repeat.tick(None, now, &config), None);
        assert_eq!(repeat.tick(held, now, &config), held);
    }
}
