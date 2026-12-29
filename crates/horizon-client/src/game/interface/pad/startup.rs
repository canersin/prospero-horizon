//! The controller on the title shown while resources load, which has the keyboard's focus and none of the
//! pad's: the D-pad and the left stick are the arrows, and the confirm and back buttons Enter and Escape.
use super::super::{event_loop::EventLoopCtl, loading_screen::Loading};
#[cfg(target_vendor = "ps5")]
use horizon_client::console_launcher::Feel;
use horizon_client::gamepad::{Button, PadState};
#[cfg(target_vendor = "ps5")]
use horizon_client::gamepad::{GlyphStyle, Rumble};
#[cfg(target_vendor = "ps5")]
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

/// How far the stick is an arrow.
const ARROW: f32 = 0.5;

fn keys(state: &PadState) -> [(KeyCode, bool); 6] {
    let [x, y] = state.left;
    [
        (KeyCode::ArrowUp, state.held(Button::DPadUp) || y > ARROW),
        (
            KeyCode::ArrowDown,
            state.held(Button::DPadDown) || y < -ARROW,
        ),
        (
            KeyCode::ArrowLeft,
            state.held(Button::DPadLeft) || x < -ARROW,
        ),
        (
            KeyCode::ArrowRight,
            state.held(Button::DPadRight) || x > ARROW,
        ),
        (KeyCode::Enter, state.held(Button::South)),
        (KeyCode::Escape, state.held(Button::East)),
    ]
}

impl Loading {
    pub(in crate::game) fn poll_menu_pad(&mut self, event_loop: &dyn EventLoopCtl) {
        if !self.settings.controller.enabled {
            return;
        }
        let state = match self.pads.feed {
            Some(state) => state,
            None => self.pads.read(),
        };
        let before = std::mem::replace(&mut self.pads.last_hardware, state);
        for ((key, down), (_, was)) in keys(&state).into_iter().zip(keys(&before)) {
            if down && !was {
                self.menu_pad_key(event_loop, key);
            }
        }
    }
}

/// How long a direction is held before it repeats, then how often.
#[cfg(target_vendor = "ps5")]
const REPEAT: [Duration; 2] = [Duration::from_millis(400), Duration::from_millis(110)];

/// The controllers in the console's launcher, which opens before there is a game: any of them drives it.
#[cfg(target_vendor = "ps5")]
#[derive(Default)]
pub(in crate::game) struct LauncherPads {
    pads: super::Pads,
    last: PadState,
    /// When the held direction is pressed again.
    repeat: Option<Instant>,
}

#[cfg(target_vendor = "ps5")]
impl LauncherPads {
    /// The buttons pressed since the last call; the left stick is the D-pad too.
    pub(in crate::game) fn pressed(&mut self) -> Vec<Button> {
        let mut state = self.pads.read();
        self.pads.buzz_on();
        let [x, y] = state.left;
        let tilted = [
            (Button::DPadUp, y > ARROW),
            (Button::DPadDown, y < -ARROW),
            (Button::DPadLeft, x < -ARROW),
            (Button::DPadRight, x > ARROW),
        ];
        for (button, _) in tilted.iter().filter(|(_, tilted)| *tilted) {
            state.set(*button, true);
        }
        let last = std::mem::replace(&mut self.last, state);
        let arrows = tilted.map(|(button, _)| button);
        let (now, held) = (Instant::now(), arrows.iter().any(|b| state.held(*b)));
        let mut pressed: Vec<Button> = Button::ALL.into_iter().collect();
        pressed.retain(|b| state.held(*b) && !last.held(*b));
        if !held {
            self.repeat = None;
        } else if pressed.iter().any(|b| arrows.contains(b)) {
            self.repeat = Some(now + REPEAT[0]);
        } else if self.repeat.is_some_and(|at| at <= now) {
            self.repeat = Some(now + REPEAT[1]);
            pressed.extend(arrows.into_iter().filter(|b| state.held(*b)));
        }
        pressed
    }

    /// A press in the hands: light enough to go on with.
    pub(in crate::game) fn feel(&mut self, feel: Feel, strength: f32) {
        let steps = match feel {
            Feel::Step => Rumble::KeyStep.shape(),
            Feel::Press => Rumble::KeyPress.shape(),
            Feel::Refused => Rumble::Refused.shape(),
        };
        self.pads.buzz(&steps, strength, 0.0);
    }

    pub(in crate::game) fn still(&mut self) {
        self.pads.release_hardware();
    }

    pub(in crate::game) fn style(&self) -> GlyphStyle {
        self.pads.style
    }
}
