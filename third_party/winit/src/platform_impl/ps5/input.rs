//! The console's USB and Bluetooth keyboards and mice, read on a thread of their own through its
//! `libSceKeyboard` and `libSceMouse`. A title has to load both; without them there is no input here.
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::Weak;
use std::time::{Duration, Instant};

use super::event_loop::Shared;
use super::keymap::{Held, Layout};

/// How often the devices are read. The console keeps what happened between two reads.
const EVERY: Duration = Duration::from_millis(4);
/// How long a device that didn't open is left alone.
const RETRY: Duration = Duration::from_secs(2);
/// A held key repeats after this long, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(450);
const REPEAT_EVERY: Duration = Duration::from_millis(35);
/// A receiver for both can put its keyboard at the second place.
const PLACES: usize = 4;
/// The keyboard read past the console's library.
const DIRECT: usize = PLACES;
const RECORDS: usize = 32;

unsafe extern "C" {
    /// tools/ps5/title/modules.c
    fn title_module(
        id: u16,
        module: *const c_char,
        names: *const *const c_char,
        functions: *mut *const c_void,
        count: c_int,
    ) -> c_int;
    fn sceUserServiceInitialize(parameters: *const c_void) -> c_int;
    fn sceUserServiceGetInitialUser(user: *mut i32) -> c_int;
    fn sceSystemServiceParamGetInt(parameter: i32, value: *mut i32) -> c_int;
}

/// What a keyboard or mouse did, in order.
#[derive(Clone, Copy, Debug)]
pub(super) enum Input {
    /// A key by its HID usage; `held` is what else was down with it, itself included.
    Key { usage: u16, down: bool, repeat: bool, held: Held },
    Motion { x: f64, y: f64 },
    /// Bit `button` of the mouse's button word.
    Button { button: u32, down: bool },
    Wheel { x: f32, y: f32 },
    /// No mouse is connected any more.
    MouseGone,
}

/// One record of `sceKeyboardRead`: everything held at that moment.
#[repr(C)]
#[derive(Clone, Copy)]
struct KeyboardRecord {
    timestamp: u64,
    /// The console's own screens have the keyboard.
    intercepted: u8,
    reserved: [u8; 7],
    connected: u8,
    reserved_too: [u8; 3],
    length: i32,
    leds: u32,
    /// Usages 0xE0 to 0xE7, a bit each.
    modifiers: u32,
    keys: [u16; 16],
    rest: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseRecord {
    timestamp: u64,
    connected: u8,
    reserved: [u8; 3],
    buttons: u32,
    x: i32,
    y: i32,
    wheel: i32,
    tilt: i32,
    rest: [u8; 8],
}

const _: () = assert!(size_of::<KeyboardRecord>() == 96 && size_of::<MouseRecord>() == 40);

const CAPS_LOCK: u32 = 1 << 1;
const BUTTONS: u32 = 5;
const INTERCEPTED: u32 = 1 << 31;

/// One of the two libraries: they have the same four functions.
struct Library<Record> {
    open: unsafe extern "C" fn(i32, i32, i32, *const u64) -> c_int,
    read: unsafe extern "C" fn(i32, *mut Record, i32) -> c_int,
    close: unsafe extern "C" fn(i32) -> c_int,
    user: i32,
    handles: [Option<i32>; PLACES],
    tried: Option<Instant>,
}

impl<Record: Copy> Library<Record> {
    fn load(id: u16, module: &CStr, names: [&CStr; 4], user: i32) -> Option<Self> {
        let names = names.map(CStr::as_ptr);
        let mut found = [std::ptr::null::<c_void>(); 4];
        // SAFETY: four names, and room for as many addresses.
        let complete =
            unsafe { title_module(id, module.as_ptr(), names.as_ptr(), found.as_mut_ptr(), 4) };
        if complete == 0 {
            return None;
        }
        let [init, open, read, close] = found;
        // SAFETY: the console's functions of those names have these types, and none is null.
        let library = unsafe {
            let init: unsafe extern "C" fn() -> c_int = std::mem::transmute(init);
            init();
            Self {
                open: std::mem::transmute::<*const c_void, _>(open),
                read: std::mem::transmute::<*const c_void, _>(read),
                close: std::mem::transmute::<*const c_void, _>(close),
                user,
                handles: [None; PLACES],
                tried: None,
            }
        };
        Some(library)
    }

    /// Hands every new record to `each` with the place it is from; `None` when that place was lost.
    fn read(&mut self, mut each: impl FnMut(usize, Option<&Record>)) {
        if self.handles.contains(&None) && self.tried.map_or(true, |at| at.elapsed() >= RETRY) {
            let first = self.tried.replace(Instant::now()).is_none();
            for (place, handle) in self.handles.iter_mut().enumerate().filter(|(_, h)| h.is_none()) {
                let parameters = 0;
                // SAFETY: the library is up; the parameters are the empty ones it documents by use.
                let opened = unsafe { (self.open)(self.user, 0, place as i32, &parameters) };
                *handle = (opened >= 0).then_some(opened);
                if opened < 0 && first {
                    eprintln!("Input device {place}: not opened ({opened:#x})");
                }
            }
        }
        for place in 0..PLACES {
            let Some(handle) = self.handles[place] else { continue };
            let mut records = [const { std::mem::MaybeUninit::<Record>::zeroed() }; RECORDS];
            // SAFETY: the handle is open and there is room for the records asked for.
            let count =
                unsafe { (self.read)(handle, records.as_mut_ptr().cast(), RECORDS as i32) };
            if count < 0 {
                // SAFETY: the handle is open, and not used after this.
                unsafe { (self.close)(handle) };
                self.handles[place] = None;
                each(place, None);
            }
            for record in records.iter().take(count.max(0) as usize) {
                // SAFETY: zeroed, then written by the console; any bit pattern is a valid record.
                each(place, Some(unsafe { record.assume_init_ref() }));
            }
        }
    }
}

/// Another event loop opens them again.
impl<Record> Drop for Library<Record> {
    fn drop(&mut self) {
        for handle in self.handles.iter().flatten() {
            // SAFETY: the handle is open, and not used after this.
            unsafe { (self.close)(*handle) };
        }
    }
}

#[derive(Default)]
struct Keyboards {
    held: [Held; PLACES + 1],
    /// Connected, and taken by the console's own screens: said when it changes.
    state: [(bool, bool); PLACES + 1],
    /// The direct keyboard's Caps Lock, which it leaves to its reader.
    caps: bool,
    repeat: Option<(u16, Instant)>,
}

impl Keyboards {
    fn all(&self) -> Held {
        self.held.iter().fold(Held::default(), |all, held| all.with(held))
    }

    fn record(&mut self, place: usize, record: Option<&KeyboardRecord>, out: &mut Vec<Input>) {
        let state = record.map_or((false, false), |r| (r.connected != 0, r.intercepted != 0));
        if std::mem::replace(&mut self.state[place], state) != state {
            eprintln!("Keyboard {place}: connected {}, intercepted {}", state.0, state.1);
        }
        let mut now = Held::default();
        if let Some(record) = record.filter(|r| r.connected != 0 && r.intercepted == 0) {
            now.caps = record.leds & CAPS_LOCK != 0;
            // Usages 1 to 3 are the keyboard's errors.
            record.keys.iter().filter(|key| **key > 3).for_each(|key| now.set(*key, true));
            (0..8).filter(|bit| record.modifiers & (1 << bit) != 0).for_each(|bit| now.set(0xe0 + bit, true));
        }
        let before = self.all();
        self.held[place] = now;
        let after = self.all();
        // Releases first, then modifiers before the keys pressed with them.
        let changed = |down: bool| {
            (0xe0..0x100).chain(4..0xe0).filter(move |key| {
                before.get(*key) != after.get(*key) && after.get(*key) == down
            })
        };
        for (down, usage) in changed(false).map(|k| (false, k)).chain(changed(true).map(|k| (true, k))) {
            out.push(Input::Key { usage, down, repeat: false, held: after });
            if down && usage < 0xe0 {
                self.repeat = Some((usage, Instant::now() + REPEAT_AFTER));
            }
        }
    }

    /// What the direct keyboard holds; `None` when it is gone.
    fn direct(&mut self, keys: Option<horizon_ps5_pad::Keys>, out: &mut Vec<Input>) {
        const CAPS_LOCK_KEY: u8 = 0x39;
        let record = keys.map(|keys| {
            let was_down = self.held[DIRECT].get(CAPS_LOCK_KEY.into());
            self.caps ^= keys.held.contains(&CAPS_LOCK_KEY) && !was_down;
            let mut held = [0; 16];
            held.iter_mut().zip(keys.held).for_each(|(to, key)| *to = key.into());
            KeyboardRecord {
                timestamp: 0,
                intercepted: 0,
                reserved: [0; 7],
                connected: 1,
                reserved_too: [0; 3],
                length: 0,
                leds: if self.caps { CAPS_LOCK } else { 0 },
                modifiers: keys.modifiers.into(),
                keys: held,
                rest: [0; 32],
            }
        });
        self.record(DIRECT, record.as_ref(), out);
    }

    /// The console's own library reports a keyboard.
    fn reported(&self) -> bool {
        self.state[..PLACES].iter().any(|(connected, _)| *connected)
    }

    fn repeat(&mut self, now: Instant, out: &mut Vec<Input>) {
        let Some((usage, at)) = self.repeat else { return };
        let held = self.all();
        if !held.get(usage) {
            self.repeat = None;
        } else if now >= at {
            out.push(Input::Key { usage, down: true, repeat: true, held });
            self.repeat = Some((usage, now + REPEAT_EVERY));
        }
    }
}

#[derive(Default)]
struct Mice {
    connected: [bool; PLACES],
    buttons: [u32; PLACES],
}

impl Mice {
    fn record(&mut self, place: usize, record: Option<&MouseRecord>, out: &mut Vec<Input>) {
        let was_connected = self.connected.contains(&true);
        let record = record.filter(|r| r.connected != 0);
        self.connected[place] = record.is_some();
        let record = record.filter(|r| r.buttons & INTERCEPTED == 0);
        let held = |buttons: &[u32; PLACES]| buttons.iter().fold(0, |all, one| all | one);
        let before = held(&self.buttons);
        self.buttons[place] = record.map_or(0, |r| r.buttons & ((1 << BUTTONS) - 1));
        let after = held(&self.buttons);
        if let Some(record) = record {
            if (record.x, record.y) != (0, 0) {
                out.push(Input::Motion { x: record.x.into(), y: record.y.into() });
            }
        }
        for button in (0..BUTTONS).filter(|button| (before ^ after) & (1 << button) != 0) {
            out.push(Input::Button { button, down: after & (1 << button) != 0 });
        }
        if let Some(record) = record {
            if (record.wheel, record.tilt) != (0, 0) {
                out.push(Input::Wheel { x: record.tilt as f32, y: record.wheel as f32 });
            }
        }
        if was_connected && !self.connected.contains(&true) {
            out.push(Input::MouseGone);
        }
    }
}

/// The layout of the console's language: its keyboards report keys, not characters.
pub(super) fn layout() -> Layout {
    const LANGUAGE: i32 = 1;
    const TURKISH: i32 = 19;
    let mut language = -1;
    // SAFETY: writes the one number.
    let read = unsafe { sceSystemServiceParamGetInt(LANGUAGE, &mut language) };
    if read >= 0 && language == TURKISH {
        Layout::TurkishQ
    } else {
        Layout::Us
    }
}

/// Reads until the event loop is gone.
pub(super) fn run(shared: Weak<Shared>) {
    let mut user = -1;
    // SAFETY: no parameters, and room for the user. A service already up only returns an error.
    unsafe {
        sceUserServiceInitialize(std::ptr::null());
        sceUserServiceGetInitialUser(&mut user);
    }
    let mut keyboard = Library::<KeyboardRecord>::load(
        0x106,
        c"libSceKeyboard",
        [c"sceKeyboardInit", c"sceKeyboardOpen", c"sceKeyboardRead", c"sceKeyboardClose"],
        user,
    );
    let mut mouse = Library::<MouseRecord>::load(
        0xa9,
        c"libSceMouse",
        [c"sceMouseInit", c"sceMouseOpen", c"sceMouseRead", c"sceMouseClose"],
        user,
    );
    let (mut keyboards, mut mice) = (Keyboards::default(), Mice::default());
    let mut direct = horizon_ps5_pad::UsbKeyboard::default();
    let (mut key_seen, mut mouse_seen) = (false, false);
    loop {
        let mut inputs = Vec::new();
        if let Some(keyboard) = &mut keyboard {
            keyboard.read(|place, record| keyboards.record(place, record, &mut inputs));
        }
        for keys in direct.read(keyboards.reported()) {
            keyboards.direct(keys, &mut inputs);
        }
        keyboards.repeat(Instant::now(), &mut inputs);
        if !key_seen && !inputs.is_empty() {
            key_seen = true;
            eprintln!("Keyboard: first key read");
        }
        let keys = inputs.len();
        if let Some(mouse) = &mut mouse {
            mouse.read(|place, record| mice.record(place, record, &mut inputs));
        }
        if !mouse_seen && inputs.len() > keys {
            mouse_seen = true;
            eprintln!("Mouse: first movement read");
        }
        let Some(shared) = shared.upgrade() else { return };
        if !inputs.is_empty() {
            shared.input(inputs);
        }
        drop(shared);
        std::thread::sleep(EVERY);
    }
}
