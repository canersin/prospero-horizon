use super::{Reading, Sample, USERS, reading, seat};
use std::ffi::{c_int, c_void};
use std::time::{Duration, Instant};

// tools/ps5/link.py links both modules.

unsafe extern "C" {
    fn scePadInit() -> c_int;
    fn scePadOpen(user: i32, kind: i32, index: i32, parameters: *const c_void) -> c_int;
    fn scePadClose(handle: i32) -> c_int;
    fn scePadGetHandle(user: i32, kind: i32, index: i32) -> c_int;
    fn scePadRead(handle: i32, samples: *mut Sample, capacity: i32) -> c_int;
    fn scePadSetVibrationMode(handle: i32, mode: i32) -> c_int;
    fn scePadSetVibration(handle: i32, motors: *const [u8; 2]) -> c_int;
    fn scePadSetLightBar(handle: i32, colour: *const [u8; 4]) -> c_int;
    fn scePadResetLightBar(handle: i32) -> c_int;
}

unsafe extern "C" {
    fn sceUserServiceInitialize(parameters: *const c_void) -> c_int;
    fn sceUserServiceGetInitialUser(user: *mut i32) -> c_int;
    fn sceUserServiceGetLoginUserIdList(users: *mut [i32; USERS]) -> c_int;
}

/// The vibration mode that takes two motors' strengths; the other plays haptics as sound.
const TWO_MOTORS: i32 = 2;
/// The most samples the console keeps between two reads.
const KEPT: usize = 64;
/// How long a pad that would not open is left alone, and how often signed-in users are looked for.
const RETRY: Duration = Duration::from_secs(1);

/// The controllers of the console's signed-in users: first the one who started the title. A user keeps
/// its place, signed out too, until another needs it.
#[derive(Default)]
pub struct Pads {
    users: [Option<i32>; USERS],
    pads: [Pad; USERS],
    looked: Option<Instant>,
    error: Option<String>,
}

impl Pads {
    /// What the pad in a place did since its last read, oldest first, its state now last. `None` for a
    /// moment it was away. Never empty: a pad that didn't change reads as it was.
    pub fn read(&mut self, place: usize) -> Vec<Option<Reading>> {
        if self.looked.is_none_or(|at| at.elapsed() >= RETRY) {
            self.look();
        }
        match self.users[place] {
            Some(user) => self.pads[place].read(user),
            None => vec![None],
        }
    }

    /// Why a pad could not be opened, once for each user.
    pub fn take_error(&mut self) -> Option<String> {
        let pads = self.pads.iter_mut().find_map(|pad| pad.error.take());
        self.error.take().or(pads)
    }

    /// The low and the high motor's strength, until the next call.
    pub fn vibrate(&self, place: usize, motors: [u8; 2]) {
        self.pads[place].vibrate(motors);
    }

    /// The light bar's colour; `None` gives it back to the console.
    pub fn light(&self, place: usize, colour: Option<[u8; 3]>) {
        self.pads[place].light(colour);
    }

    fn look(&mut self) {
        let first = self.looked.replace(Instant::now()).is_none();
        let (mut starter, mut signed_in) = (-1, [-1; USERS]);
        // SAFETY: each takes what the console documents by use: no parameters, or room for its answer.
        // Initializing a service that is already up only returns an error.
        let (found, listed) = unsafe {
            if first {
                sceUserServiceInitialize(std::ptr::null());
                scePadInit();
            }
            (
                sceUserServiceGetInitialUser(&mut starter),
                sceUserServiceGetLoginUserIdList(&mut signed_in),
            )
        };
        let mut there: Vec<i32> = Vec::with_capacity(USERS + 1);
        there.extend((found >= 0).then_some(starter));
        there.extend(signed_in.iter().filter(|_| listed >= 0));
        there.retain(|user| *user >= 0);
        if first && there.is_empty() {
            self.error = Some(format!("no user ({found:#x}, {listed:#x})"));
        }
        let before = self.users;
        seat(&mut self.users, &there);
        for (place, pad) in self.pads.iter_mut().enumerate() {
            if self.users[place] != before[place] {
                *pad = Pad::default();
            }
        }
    }
}

/// A user's controller.
#[derive(Default)]
struct Pad {
    handle: Option<i32>,
    tried: Option<Instant>,
    /// The last error of opening it, reported once.
    error: Option<String>,
    last: Option<Reading>,
}

impl Pad {
    fn read(&mut self, user: i32) -> Vec<Option<Reading>> {
        self.open(user);
        let Some(handle) = self.handle else {
            return vec![None];
        };
        let mut samples = [const { std::mem::MaybeUninit::<Sample>::zeroed() }; KEPT];
        // SAFETY: the handle is open and there is room for the samples asked for.
        let count = unsafe { scePadRead(handle, samples.as_mut_ptr().cast(), KEPT as i32) };
        let readings: Vec<_> = samples
            .iter()
            .take(usize::try_from(count).unwrap_or(0))
            // SAFETY: zeroed and then written by the console; every bit pattern is a valid Sample.
            .map(|sample| reading(unsafe { sample.assume_init_ref() }))
            .collect();
        if count < 0 {
            self.last = None;
        } else if let Some(last) = readings.last() {
            self.last = *last;
            return readings;
        }
        vec![self.last]
    }

    fn vibrate(&self, motors: [u8; 2]) {
        if let Some(handle) = self.handle {
            // SAFETY: the handle is open; the console copies the two strengths.
            unsafe { scePadSetVibration(handle, &motors) };
        }
    }

    fn light(&self, colour: Option<[u8; 3]>) {
        let Some(handle) = self.handle else { return };
        // SAFETY: the handle is open; the console copies the colour.
        unsafe {
            match colour {
                Some([red, green, blue]) => scePadSetLightBar(handle, &[red, green, blue, 0]),
                None => scePadResetLightBar(handle),
            }
        };
    }

    /// A title can start before the console has published the pad, so opening is tried again.
    fn open(&mut self, user: i32) {
        if self.handle.is_some() || self.tried.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        let first = self.tried.replace(Instant::now()).is_none();
        // SAFETY: opens the user's standard pad, or finds the handle this title already has.
        let handle = unsafe {
            match scePadOpen(user, 0, 0, std::ptr::null()) {
                handle if handle >= 0 => handle,
                refused => match scePadGetHandle(user, 0, 0) {
                    handle if handle >= 0 => handle,
                    _ => refused,
                },
            }
        };
        if handle >= 0 {
            // SAFETY: the handle was just opened.
            unsafe { scePadSetVibrationMode(handle, TWO_MOTORS) };
            self.handle = Some(handle);
        } else if first {
            self.error = Some(format!("user {user:#x}, open {handle:#x}"));
        }
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        if let Some(handle) = self.handle {
            // SAFETY: the handle is open and not used after this.
            unsafe { scePadClose(handle) };
        }
    }
}
