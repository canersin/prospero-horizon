//! The PlayStation 5's sound output, `libSceAudioOut` (docs/ps5.md). A title plays on its main port, and the
//! system decides where that is heard: the television, a controller's headphones or a headset.
#![cfg(target_vendor = "ps5")]
use std::ffi::{c_char, c_int, c_void};

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// The frames the console takes at once: 11 ms, and one more waits its turn.
pub const GRAIN: usize = 512;
/// The system user's main port, 16-bit stereo.
const SYSTEM_USER: c_int = 0xff;
const MAIN: c_int = 0;
const STEREO_16: u32 = 1;
/// `sceAudioOutInit` when something in the title did it before.
const ALREADY: c_int = 0x8026_000e_u32 as c_int;

unsafe extern "C" {
    /// tools/ps5/title/modules.c
    fn title_module(
        id: u16,
        module: *const c_char,
        names: *const *const c_char,
        functions: *mut *const c_void,
        count: c_int,
    ) -> c_int;
}

/// The console's functions.
#[derive(Clone, Copy)]
struct Functions {
    init: unsafe extern "C" fn() -> c_int,
    open: unsafe extern "C" fn(c_int, c_int, c_int, u32, u32, u32) -> c_int,
    /// Returns once the console has room for the grain.
    output: unsafe extern "C" fn(c_int, *const c_void) -> c_int,
    close: unsafe extern "C" fn(c_int) -> c_int,
}

impl Functions {
    fn find() -> Option<Self> {
        let names = [
            c"sceAudioOutInit",
            c"sceAudioOutOpen",
            c"sceAudioOutOutput",
            c"sceAudioOutClose",
        ]
        .map(|name| name.as_ptr());
        let mut found = [std::ptr::null::<c_void>(); 4];
        // SAFETY: four names, and room for as many addresses. A title has this module from its start: there is no
        // number to load it by.
        let complete = unsafe {
            title_module(
                0,
                c"libSceAudioOut".as_ptr(),
                names.as_ptr(),
                found.as_mut_ptr(),
                4,
            )
        };
        // SAFETY: `Functions` is those four in that order, with the types the console's have; none is null when
        // the module is complete.
        (complete != 0).then(|| unsafe { std::mem::transmute::<[*const c_void; 4], Self>(found) })
    }
}

/// An open port.
pub struct Output {
    console: Functions,
    port: c_int,
    /// The console still reads the one before while the next is filled.
    grains: [Vec<i16>; 2],
    turn: usize,
}

impl Output {
    pub fn open() -> Result<Self, String> {
        let console = Functions::find().ok_or("the console gives no sound output")?;
        // SAFETY: the console's own function, as declared.
        let ready = unsafe { (console.init)() };
        if ready < 0 && ready != ALREADY {
            return Err(format!("sceAudioOutInit: {ready:#x}"));
        }
        // SAFETY: as above.
        let port = unsafe { (console.open)(SYSTEM_USER, MAIN, 0, GRAIN as u32, RATE, STEREO_16) };
        if port < 0 {
            return Err(format!("sceAudioOutOpen: {port:#x}"));
        }
        Ok(Self {
            console,
            port,
            grains: [(); 2].map(|()| vec![0; GRAIN * CHANNELS]),
            turn: 0,
        })
    }

    /// Plays the next grain, once there is room for it; else what the console answered.
    pub fn play(&mut self, fill: impl FnOnce(&mut [i16])) -> Result<(), c_int> {
        let grain = &mut self.grains[self.turn];
        fill(grain);
        // SAFETY: the port is open and the grain as long as it was opened for. It is written again only after the
        // console took another.
        let taken = unsafe { (self.console.output)(self.port, grain.as_ptr().cast()) };
        self.turn ^= 1;
        if taken < 0 { Err(taken) } else { Ok(()) }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: the port is open. Without a grain the console waits for the last one, so nothing reads them after.
        unsafe {
            (self.console.output)(self.port, std::ptr::null());
            (self.console.close)(self.port);
        }
    }
}
