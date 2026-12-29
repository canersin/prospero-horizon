//! Horizon's own: a highlight that goes from one place to the next like jelly. Its front edge runs ahead, the
//! others catch up, and each swings a little past its end.
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// Left, top, width, height.
type Area = [f32; 4];

/// How fast the edge in front and the one behind swing, in radians a second, and how soon they are still.
const FRONT: f32 = 30.0;
const BEHIND: f32 = 17.0;
const DAMPING: f32 = 0.5;
/// How far past its end an edge swings at most, and how much thinner a stretched one gets.
const PAST: f32 = 10.0;
const THINNER: f32 = 6.0;
/// The speed a press pushes the edges in with.
const PUSH: f32 = 190.0;
/// What wasn't drawn for this long begins anew.
const GONE: Duration = Duration::from_millis(150);

/// Where a highlight is on its way. It moves as it is drawn, whatever draws it.
#[derive(Debug, Default)]
pub struct Wobble(RefCell<Option<(Jelly, Instant)>>);

impl Wobble {
    /// Where it is by now, on its way to `to`. What wasn't there springs up in place.
    pub fn towards(&self, to: Area) -> Area {
        let now = Instant::now();
        let mut state = self.0.borrow_mut();
        let known = state.take().filter(|(_, at)| now - *at < GONE);
        let (mut jelly, at) = known.unwrap_or_else(|| (Jelly::new(to), now));
        jelly.go(to, (now - at).as_secs_f32());
        let area = jelly.area();
        *state = Some((jelly, now));
        area
    }

    /// It was pressed: in, and back out.
    pub fn push(&self) {
        if let Some((jelly, _)) = self.0.borrow_mut().as_mut() {
            for (speed, inwards) in jelly.speed.iter_mut().zip([1.0, 1.0, -1.0, -1.0]) {
                *speed += PUSH * inwards;
            }
        }
    }
}

/// The left, top, right and bottom edge, each on a spring of its own.
#[derive(Debug)]
struct Jelly {
    at: [f32; 4],
    speed: [f32; 4],
    to: [f32; 4],
    pace: [f32; 4],
    /// Which way each goes, 1 or -1.
    way: [f32; 4],
}

fn edges([x, y, w, h]: Area) -> [f32; 4] {
    [x, y, x + w, y + h]
}

impl Jelly {
    fn new(area: Area) -> Self {
        let to = edges(area);
        let by = (area[2].min(area[3]) * 0.12).min(PAST);
        let way = [-1.0, -1.0, 1.0, 1.0];
        Self {
            at: std::array::from_fn(|i| to[i] - way[i] * by),
            speed: [0.0; 4],
            to,
            pace: [FRONT; 4],
            way,
        }
    }

    fn go(&mut self, area: Area, seconds: f32) {
        let to = edges(area);
        if to != self.to {
            self.to = to;
            for i in 0..4 {
                self.way[i] = if to[i] < self.at[i] { -1.0 } else { 1.0 };
                // The right and lower edges are in front on the way right and down.
                let front = (self.way[i] > 0.0) == (i >= 2);
                self.pace[i] = if front { FRONT } else { BEHIND };
            }
        }
        for i in 0..4 {
            self.swing(i, seconds);
        }
    }

    /// A damped spring after `seconds`, exactly: the same at any frame rate.
    fn swing(&mut self, i: usize, seconds: f32) {
        let fade = DAMPING * self.pace[i];
        let turn = self.pace[i] * (1.0 - DAMPING * DAMPING).sqrt();
        let away = self.at[i] - self.to[i];
        let side = (self.speed[i] + fade * away) / turn;
        let (sin, cos) = (turn * seconds).sin_cos();
        let left = (-fade * seconds).exp();
        let away_now = left * (away * cos + side * sin);
        self.speed[i] = left * turn * (side * cos - away * sin) - fade * away_now;
        self.at[i] = self.to[i] + away_now;
        if away_now * self.way[i] > PAST {
            self.at[i] = self.to[i] + PAST * self.way[i];
            self.speed[i] = 0.0;
        }
    }

    /// As much of it as it is long is missing from its other side.
    fn area(&self) -> Area {
        let [x, y, right, bottom] = self.at;
        let (w, h) = ((right - x).max(1.0), (bottom - y).max(1.0));
        let [left, top, to_right, to_bottom] = self.to;
        let thinner = |long: f32, rest: f32, across: f32| {
            let part = (long / rest.max(1.0) - 1.0) * 0.12;
            (part * across).clamp(-THINNER / 2.0, THINNER)
        };
        let from_h = thinner(w, to_right - left, h);
        let from_w = thinner(h, to_bottom - top, w);
        [x + from_w / 2.0, y + from_h / 2.0, w - from_w, h - from_h]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Area = [0.0, 0.0, 50.0, 38.0];
    const NEXT: Area = [56.0, 0.0, 50.0, 38.0];

    /// Each picture's area over `seconds` at `rate` pictures a second.
    fn way(rate: u32, seconds: f32) -> Vec<Area> {
        let mut jelly = Jelly::new(KEY);
        jelly.go(KEY, 5.0);
        let pictures = (seconds * rate as f32).round() as u32;
        (0..pictures)
            .map(|_| {
                jelly.go(NEXT, 1.0 / rate as f32);
                jelly.area()
            })
            .collect()
    }

    #[test]
    fn it_stretches_swings_past_and_settles() {
        let way = way(60, 1.5);
        assert!(way.iter().any(|area| area[2] > 60.0), "stretched");
        let right = way.iter().map(|[x, _, w, _]| x + w).fold(0.0, f32::max);
        assert!(right > 108.0 && right <= 116.1, "past its end: {right}");
        for (at, to) in way.last().unwrap().iter().zip(NEXT) {
            assert!((at - to).abs() < 0.1, "{at} {to}");
        }
    }

    #[test]
    fn it_moves_the_same_at_any_frame_rate() {
        let (slow, fast) = (way(30, 0.2), way(120, 0.2));
        for (slow, fast) in slow.last().unwrap().iter().zip(fast.last().unwrap()) {
            assert!((slow - fast).abs() < 0.1, "{slow} {fast}");
        }
    }

    #[test]
    fn a_far_way_never_turns_it_inside_out() {
        let mut jelly = Jelly::new([0.0, 0.0, 50.0, 38.0]);
        for _ in 0..90 {
            jelly.go([1000.0, 0.0, 50.0, 38.0], 1.0 / 60.0);
            assert!(jelly.area()[2] > 25.0, "{:?}", jelly.area());
        }
    }
}
