//! How evenly the frames came, a line every ten seconds: a console shows no counter to read out, and a player who says
//! it stutters has only `title.log` to send.
use horizon_client::spans::{Span, culprit};

/// Whether it is written: `title.log` is the console's.
pub(in crate::game) const LOGGED: bool = cfg!(target_vendor = "ps5");

const WINDOW_MS: f32 = 10_000.0;
/// Two refreshes at 60 Hz: a frame this late is seen.
const LATE_MS: f32 = 33.4;

/// A frame's whole time, and the thread's own part of it, in milliseconds.
#[derive(Clone, Copy, Default)]
pub(in crate::game) struct Times {
    pub whole: f32,
    pub cpu: f32,
}

#[derive(Default)]
pub(in crate::game) struct FrameTimes {
    frames: Vec<f32>,
    /// The longest frame, and the step that took most of it.
    worst: Times,
    step: Option<(String, f32)>,
}

impl FrameTimes {
    /// A frame in play and the spans recorded in it. The line, when the window is over.
    pub(in crate::game) fn frame(&mut self, times: Times, spans: &[Span]) -> Option<String> {
        self.frames.push(times.whole);
        if times.whole > self.worst.whole {
            self.worst = times;
            self.step = culprit(spans);
        }
        let total: f32 = self.frames.iter().sum();
        if total < WINDOW_MS {
            return None;
        }
        let Self {
            mut frames,
            worst,
            step,
        } = std::mem::take(self);
        frames.sort_by(f32::total_cmp);
        let at = |share: usize| frames[(frames.len() - 1) * share / 100];
        let late = frames.iter().filter(|ms| **ms > LATE_MS).count();
        let (step, step_ms) = step.unwrap_or_else(|| ("nothing timed".into(), 0.0));
        Some(format!(
            "frames: {:.0} a second, middle {:.1} ms, 99% within {:.1} ms, {late} over {LATE_MS} ms, longest {:.1} ms \
             (this thread {:.1} ms, most of it {step} {step_ms:.1} ms)",
            frames.len() as f32 * 1000.0 / total,
            at(50),
            at(99),
            worst.whole,
            worst.cpu,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_names_its_longest_frame_and_what_took_it() {
        let mut times = FrameTimes::default();
        let span = |name, ms| Span {
            name,
            ms,
            cpu_ms: None,
            depth: 0,
        };
        let frame = |whole, cpu| Times { whole, cpu };
        for _ in 0..490 {
            assert_eq!(times.frame(frame(20.0, 5.0), &[span("draw", 4.0)]), None);
        }
        let slow = [span("tick", 100.0), span("draw", 4.0)];
        assert_eq!(times.frame(frame(120.0, 110.0), &slow), None);
        let line = (0..10).find_map(|_| times.frame(frame(20.0, 5.0), &[span("draw", 4.0)]));
        assert_eq!(
            line.unwrap(),
            "frames: 50 a second, middle 20.0 ms, 99% within 20.0 ms, 1 over 33.4 ms, longest 120.0 ms \
             (this thread 110.0 ms, most of it tick 100.0 ms)"
        );
        assert_eq!(times.frame(frame(20.0, 5.0), &[]), None);
    }
}
