//! What moves in the launcher: whatever comes into focus is where it was a moment ago and glides from there,
//! a page fades in, and the controller answers each press.
use super::view::Area;
use crate::{osk, wobble::Wobble};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How much of the way is left after a second, as a power of e: nearly all is done in an eighth of one.
const PACE: f32 = 24.0;
/// What wasn't drawn for this long begins anew.
const GONE: Duration = Duration::from_millis(150);
const FADE: Duration = Duration::from_millis(260);

/// Each thing that glides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Slot {
    Caret,
    Bar,
    /// A tile's picture.
    Icon(usize),
    /// A row's switch.
    Switch(usize),
}

/// What a press feels like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feel {
    /// Something else is in focus.
    Step,
    /// Something was done.
    Press,
    /// It couldn't be.
    Refused,
}

pub(super) struct Motion {
    began: Instant,
    opened: Instant,
    /// The ring around what is in focus, the home page's button that is, and the tab.
    pub focus: Wobble,
    pub button: Wobble,
    pub tab: Wobble,
    pub keys: osk::Motion,
    /// Where each is, and when it was last drawn.
    slots: RefCell<HashMap<Slot, (Area, Instant)>>,
    felt: Option<Feel>,
}

impl Motion {
    pub fn new() -> Self {
        Self {
            began: Instant::now(),
            opened: Instant::now(),
            focus: Wobble::default(),
            button: Wobble::default(),
            tab: Wobble::default(),
            keys: osk::Motion::default(),
            slots: RefCell::default(),
            felt: None,
        }
    }

    /// Seconds since the launcher opened.
    pub fn time(&self) -> f32 {
        self.began.elapsed().as_secs_f32()
    }

    pub fn open(&mut self) {
        self.opened = Instant::now();
        self.keys = osk::Motion::default();
    }

    pub fn feel(&mut self, feel: Feel) {
        if feel == Feel::Press {
            self.focus.push();
            self.button.push();
            self.keys.press();
        }
        self.felt = Some(feel);
    }

    pub fn felt(&mut self) -> Option<Feel> {
        self.felt.take()
    }

    /// How much of the page is still to come, 1 to 0.
    pub fn coming(&self) -> f32 {
        let left = 1.0 - part(self.opened, FADE);
        left * left * left
    }

    /// Where `slot` is by now, on its way to `to`. What wasn't there grows out of `to`'s middle.
    pub fn glide(&self, slot: Slot, to: Area) -> Area {
        let now = Instant::now();
        let mut slots = self.slots.borrow_mut();
        let known = slots.get(&slot).filter(|(_, at)| now - *at < GONE);
        let next = match known {
            Some((from, at)) => towards(*from, to, (now - *at).as_secs_f32()),
            None => {
                let [x, y, w, h] = to;
                let by = (w.min(h) * 0.08).min(8.0);
                [x + by, y + by, w - 2.0 * by, h - 2.0 * by]
            }
        };
        slots.insert(slot, (next, now));
        next
    }
}

fn part(since: Instant, all: Duration) -> f32 {
    (since.elapsed().as_secs_f32() / all.as_secs_f32()).min(1.0)
}

/// The same way in the same time, however many pictures are drawn on it.
fn towards(from: Area, to: Area, seconds: f32) -> Area {
    let left = (-PACE * seconds).exp();
    std::array::from_fn(|i| {
        let away = (from[i] - to[i]) * left;
        // Not a fraction of a pixel for ever.
        if away.abs() < 0.05 {
            to[i]
        } else {
            to[i] + away
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glide_ends_where_it_leads_at_any_frame_rate() {
        let (from, to) = ([0.0, 0.0, 10.0, 10.0], [100.0, 50.0, 20.0, 10.0]);
        let after = |frames: u32, seconds: f32| {
            (0..frames).fold(from, |at, _| towards(at, to, seconds / frames as f32))
        };
        for (slow, fast) in after(2, 0.05).into_iter().zip(after(12, 0.05)) {
            assert!((slow - fast).abs() < 0.1, "{slow} {fast}");
        }
        assert_eq!(after(60, 1.0), to);
    }
}
