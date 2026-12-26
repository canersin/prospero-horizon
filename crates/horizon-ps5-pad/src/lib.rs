//! The DualSense on a PlayStation 5 title (docs/ps5.md), through the console's `libScePad`: gilrs and the
//! HID output of `horizon-dualsense` have no backend there. The console pairs a controller with a signed-in
//! user, and a pad is opened by its user: another player signs in with another controller.
//!
//! It pairs no Xbox controller. One on a USB cable is driven here, through the `libSceUsbd` titles have for
//! accessories ([`xbox`] is its protocol).

#[cfg(target_vendor = "ps5")]
mod console;
#[cfg(target_vendor = "ps5")]
pub use console::Pads;
mod keyboard;
pub use keyboard::Keys;
#[cfg(target_vendor = "ps5")]
mod usb;
#[cfg(target_vendor = "ps5")]
mod usb_keyboard;
#[cfg(target_vendor = "ps5")]
pub use usb::XboxPad;
#[cfg(target_vendor = "ps5")]
pub use usb_keyboard::UsbKeyboard;
#[cfg_attr(not(target_vendor = "ps5"), allow(dead_code))]
mod xbox;

/// What an Xbox controller is told to the game as, whichever it is: vendor and product.
pub const XBOX_SERIES: (u16, u16) = (xbox::MICROSOFT, 0x0b12);

/// The console's button bits. It keeps the Create and PS buttons for itself.
pub mod button {
    pub const L3: u32 = 0x2;
    pub const R3: u32 = 0x4;
    pub const OPTIONS: u32 = 0x8;
    pub const UP: u32 = 0x10;
    pub const RIGHT: u32 = 0x20;
    pub const DOWN: u32 = 0x40;
    pub const LEFT: u32 = 0x80;
    pub const L1: u32 = 0x400;
    pub const R1: u32 = 0x800;
    pub const TRIANGLE: u32 = 0x1000;
    pub const CIRCLE: u32 = 0x2000;
    pub const CROSS: u32 = 0x4000;
    pub const SQUARE: u32 = 0x8000;
    pub const TOUCH_PAD: u32 = 0x10_0000;
    /// The console's own screens have the pad: its input isn't the title's.
    pub const INTERCEPTED: u32 = 0x8000_0000;
}

/// The pad at one moment. Sticks are `[x, y]` in -1..1 with right and up positive, triggers 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// `button` bits.
    pub buttons: u32,
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub triggers: [f32; 2],
}

impl Reading {
    /// Someone is using the pad: more than a stick's drift.
    pub fn touched(&self) -> bool {
        let tilted = |stick: [f32; 2]| stick[0].hypot(stick[1]) > 0.5;
        self.buttons != 0
            || tilted(self.left)
            || tilted(self.right)
            || self.triggers.iter().any(|pull| *pull > 0.5)
    }
}

/// How many users the console signs in at once.
pub const USERS: usize = 4;

/// Gives each user of `there` who has none a place: a free one, else one whose user isn't there.
#[cfg_attr(not(target_vendor = "ps5"), allow(dead_code))]
fn seat(places: &mut [Option<i32>; USERS], there: &[i32]) {
    for user in there {
        if places.contains(&Some(*user)) {
            continue;
        }
        let place = places.iter().position(Option::is_none).or_else(|| {
            places
                .iter()
                .position(|held| held.is_some_and(|held| !there.contains(&held)))
        });
        if let Some(place) = place {
            places[place] = Some(*user);
        }
    }
}

/// One sample as `scePadRead` writes it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Sample {
    buttons: u32,
    /// Left x and y, right x and y: 0..255 with 128 at rest and down positive.
    sticks: [u8; 4],
    triggers: [u8; 2],
    motion_and_touch: [u8; 66],
    connected: i32,
    timestamp: u64,
    rest: [u8; 32],
}
const _: () = assert!(
    size_of::<Sample>() == 120
        && std::mem::offset_of!(Sample, connected) == 0x4c
        && std::mem::offset_of!(Sample, timestamp) == 0x50
);

/// `None` while the controller is off or away. While the console's screens have it, it is at rest.
#[cfg_attr(not(target_vendor = "ps5"), allow(dead_code))]
fn reading(sample: &Sample) -> Option<Reading> {
    if sample.connected == 0 {
        return None;
    }
    if sample.buttons & button::INTERCEPTED != 0 {
        return Some(Reading::default());
    }
    let tilt = |value: u8| ((f32::from(value) - 128.0) / 127.0).max(-1.0);
    let [left_x, left_y, right_x, right_y] = sample.sticks.map(tilt);
    Some(Reading {
        buttons: sample.buttons,
        left: [left_x, 0.0 - left_y],
        right: [right_x, 0.0 - right_y],
        triggers: sample.triggers.map(|pull| f32::from(pull) / 255.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(buttons: u32, sticks: [u8; 4], triggers: [u8; 2]) -> Sample {
        Sample {
            buttons,
            sticks,
            triggers,
            motion_and_touch: [0xff; 66],
            connected: 1,
            timestamp: 7,
            rest: [0xff; 32],
        }
    }

    #[test]
    fn sticks_point_up_and_right_and_rest_at_zero() {
        let read = |sticks| {
            let r = reading(&sample(0, sticks, [0, 255])).unwrap();
            (r.left, r.right, r.triggers)
        };
        assert_eq!(read([128; 4]), ([0.0; 2], [0.0; 2], [0.0, 1.0]));
        // Full left and up, then full right and down.
        assert_eq!(
            read([0, 0, 255, 255]),
            ([-1.0, 1.0], [1.0, -1.0], [0.0, 1.0])
        );
    }

    #[test]
    fn a_user_keeps_its_place_until_another_needs_it() {
        let mut places = [None; USERS];
        seat(&mut places, &[7, 7, 9]);
        assert_eq!(places, [Some(7), Some(9), None, None]);
        // 9 signs out and 5 in, then 9 is back.
        seat(&mut places, &[7, 5]);
        seat(&mut places, &[7, 9, 5]);
        assert_eq!(places, [Some(7), Some(9), Some(5), None]);
        // Every place taken: the one nobody signed in holds goes.
        seat(&mut places, &[7, 5, 3, 1]);
        assert_eq!(places, [Some(7), Some(1), Some(5), Some(3)]);
    }

    #[test]
    fn a_pad_that_is_away_or_the_consoles_plays_nothing() {
        let held = sample(button::CROSS | button::INTERCEPTED, [0; 4], [255; 2]);
        assert_eq!(reading(&held), Some(Reading::default()));
        let away = Sample {
            connected: 0,
            ..sample(button::CROSS, [0; 4], [255; 2])
        };
        assert_eq!(reading(&away), None);
    }
}
