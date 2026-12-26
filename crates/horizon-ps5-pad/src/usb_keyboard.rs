//! Finds and reads the [`crate::keyboard`] of a cable, on a thread of its own: its reads wait for a key.
use super::keyboard::{Keys, interface};
use super::usb::{Handle, Seen, Usb, listed, timed_out};
use super::xbox::Device;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

/// How often a keyboard is looked for. The console gets the first of them to report one itself: opening a
/// keyboard takes it from the console.
const RETRY: Duration = Duration::from_secs(3);
/// How long a read waits, in milliseconds.
const WAIT: u32 = 100;
/// The most changes kept for a game that doesn't ask.
const KEPT: usize = 256;

#[derive(Default)]
struct State {
    /// The console reports a keyboard, so none is taken from it.
    not_needed: bool,
    connected: bool,
    new: Vec<Option<Keys>>,
}

type Shared = Mutex<State>;

/// Every update of `State` is complete before anything can panic.
fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub struct UsbKeyboard(Option<Arc<Shared>>);

impl UsbKeyboard {
    /// What changed since the last read, oldest first: what is held, or `None` when it is gone. `not_needed`: the
    /// console reports a keyboard itself. The first call starts looking for one.
    pub fn read(&mut self, not_needed: bool) -> Vec<Option<Keys>> {
        let shared = self.0.get_or_insert_with(|| {
            let shared = Arc::<Shared>::default();
            let weak = Arc::downgrade(&shared);
            let started = std::thread::Builder::new()
                .name("usb-keyboard".into())
                .spawn(move || look(&weak));
            if let Err(error) = started {
                eprintln!("USB keyboard: {error}");
            }
            shared
        });
        let mut state = lock(shared);
        state.not_needed = not_needed;
        std::mem::take(&mut state.new)
    }
}

fn look(shared: &Weak<Shared>) {
    let Some(usb) = Usb::load() else { return };
    // SAFETY: takes nothing.
    if unsafe { (usb.init)() } < 0 {
        return;
    }
    let mut seen = Seen::default();
    loop {
        std::thread::sleep(RETRY);
        let Some(needed) = shared.upgrade().map(|shared| !lock(&shared).not_needed) else {
            return;
        };
        if !needed {
            continue;
        }
        // Class 0: its interfaces say what it is.
        for (device, address, handle) in listed(usb, &mut seen, |descriptor| descriptor[4] == 0) {
            let ended = serve(usb, handle, device, shared);
            // SAFETY: the handle is open, and not used after this.
            unsafe { (usb.close)(handle) };
            if let Err(why) = ended {
                if why == NONE {
                    seen.others.insert((address, device));
                }
                seen.say(format!("USB keyboard {device}: {why}"));
            }
            if let Some(shared) = shared.upgrade() {
                let mut state = lock(&shared);
                if std::mem::take(&mut state.connected) {
                    state.new.push(None);
                }
            }
        }
    }
}

const NONE: &str = "is no keyboard";

/// Reads until the keyboard or the game is gone.
fn serve(usb: Usb, handle: Handle, device: Device, shared: &Weak<Shared>) -> Result<(), String> {
    let (number, endpoint, packet) = interface(&usb.configuration(handle)?).ok_or(NONE)?;
    usb.take(handle, number)?;
    let asked = usb.boot_reports(handle, number);
    eprintln!(
        "USB keyboard {device}: read directly, interface {number}, packets of {packet}, boot protocol and repeats {asked:?}"
    );
    let mut last = None;
    // One packet a read: a report fills its packet, which doesn't end a longer read, and that one then times out
    // with the report lost.
    let size = packet.clamp(8, 64).into();
    loop {
        let mut report = [0; 64];
        let mut length = 0;
        // SAFETY: the handle is open and the buffer as long as said.
        let result = unsafe {
            (usb.transfer)(
                handle,
                endpoint,
                report.as_mut_ptr(),
                size,
                &mut length,
                WAIT,
            )
        };
        if result != 0 && !timed_out(result) {
            return Err(format!("read {result:#x}"));
        }
        let Some(shared) = shared.upgrade() else {
            return Ok(());
        };
        let length = usize::try_from(length).unwrap_or(0).min(64);
        let Some(keys) = Keys::read(&report[..length]).filter(|keys| last != Some(*keys)) else {
            continue;
        };
        last = Some(keys);
        let mut state = lock(&shared);
        state.connected = true;
        if state.new.len() == KEPT {
            state.new.remove(0);
        }
        state.new.push(Some(keys));
    }
}
