//! An Xbox controller on a USB cable, on a thread of its own: its reads wait for the controller.
use super::Reading;
use super::xbox::{Device, Interface, Said, interface, interfaces, may_be_xbox};
use std::collections::HashSet;
use std::ffi::{c_char, c_int, c_void};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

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

/// How often a controller is looked for.
const RETRY: Duration = Duration::from_secs(2);
/// How long a read waits, in milliseconds, and so how late a vibration can start.
const WAIT: u32 = 8;
/// The most readings kept for a game that doesn't ask.
const KEPT: usize = 64;

pub(crate) type Handle = *mut c_void;
/// A device on the list, plugged in but not opened.
type Listed = *mut c_void;

/// The console's functions, which are libusb's of the same names.
#[derive(Clone, Copy)]
pub(crate) struct Usb {
    pub(crate) init: unsafe extern "C" fn() -> c_int,
    list: unsafe extern "C" fn(*mut *mut Listed) -> c_int,
    free_list: unsafe extern "C" fn(*mut Listed, c_int),
    identify: unsafe extern "C" fn(Listed, *mut u8) -> c_int,
    address: unsafe extern "C" fn(Listed) -> u8,
    open: unsafe extern "C" fn(Listed, *mut Handle) -> c_int,
    pub(crate) close: unsafe extern "C" fn(Handle),
    configure: unsafe extern "C" fn(Handle, c_int) -> c_int,
    detach: unsafe extern "C" fn(Handle, c_int) -> c_int,
    claim: unsafe extern "C" fn(Handle, c_int) -> c_int,
    describe: unsafe extern "C" fn(Handle, u8, u8, *mut u8, c_int) -> c_int,
    pub(crate) transfer: unsafe extern "C" fn(Handle, u8, *mut u8, c_int, *mut c_int, u32) -> c_int,
}

impl Usb {
    pub(crate) fn load() -> Option<Self> {
        let names = [
            c"sceUsbdInit",
            c"sceUsbdGetDeviceList",
            c"sceUsbdFreeDeviceList",
            c"sceUsbdGetDeviceDescriptor",
            c"sceUsbdGetDeviceAddress",
            c"sceUsbdOpen",
            c"sceUsbdClose",
            c"sceUsbdSetConfiguration",
            c"sceUsbdDetachKernelDriver",
            c"sceUsbdClaimInterface",
            c"sceUsbdGetDescriptor",
            c"sceUsbdInterruptTransfer",
        ]
        .map(|name| name.as_ptr());
        let mut found = [std::ptr::null::<c_void>(); 12];
        // SAFETY: twelve names, and room for as many addresses.
        let complete = unsafe {
            title_module(
                0xb7,
                c"libSceUsbd".as_ptr(),
                names.as_ptr(),
                found.as_mut_ptr(),
                12,
            )
        };
        // SAFETY: `Usb` is those twelve functions in that order, with the types the console's have; none is
        // null when the module is complete.
        (complete != 0).then(|| unsafe { std::mem::transmute::<[*const c_void; 12], Self>(found) })
    }

    /// The configuration descriptor of an open device.
    pub(crate) fn configuration(self, handle: Handle) -> Result<Vec<u8>, String> {
        const CONFIGURATION: u8 = 2;
        let mut descriptor = vec![0; 512];
        // SAFETY: the handle is open and the buffer as long as said.
        let length =
            unsafe { (self.describe)(handle, CONFIGURATION, 0, descriptor.as_mut_ptr(), 512) };
        let known = usize::try_from(length).map_err(|_| format!("no descriptor ({length:#x})"))?;
        descriptor.truncate(known);
        Ok(descriptor)
    }

    /// Takes an interface of an open device from the console.
    pub(crate) fn take(self, handle: Handle, number: u8) -> Result<(), String> {
        let number = c_int::from(number);
        // SAFETY: the handle is open. The system need not have a driver on it, nor a configuration chosen.
        let claimed = unsafe {
            (self.detach)(handle, number);
            match (self.claim)(handle, number) {
                0 => 0,
                _ => {
                    (self.configure)(handle, 1);
                    (self.claim)(handle, number)
                }
            }
        };
        if claimed == 0 {
            Ok(())
        } else {
            Err(format!("the console keeps it ({claimed:#x})"))
        }
    }

    /// Asks a keyboard for boot reports, which most send anyway, and to say again what is held 20 times a second:
    /// else a release that is lost on the way leaves its key down. What the console answered to each, `None` where it
    /// has no function for it.
    pub(crate) fn boot_reports(self, handle: Handle, number: u8) -> Option<[c_int; 2]> {
        type Control = unsafe extern "C" fn(Handle, u8, u8, u16, u16, *mut u8, u16, u32) -> c_int;
        const TO_INTERFACE: u8 = 0x21;
        /// The request and its value: the boot protocol is 0, and the time between reports is in 4 ms, in the high byte.
        const SET_PROTOCOL: (u8, u16) = (0x0b, 0);
        const SET_IDLE: (u8, u16) = (0x0a, 12 << 8);
        let mut found = std::ptr::null::<c_void>();
        // SAFETY: one name, and room for its address.
        let there = unsafe {
            title_module(
                0xb7,
                c"libSceUsbd".as_ptr(),
                &c"sceUsbdControlTransfer".as_ptr(),
                &mut found,
                1,
            )
        };
        if there == 0 {
            return None;
        }
        // SAFETY: libusb's function of that name has this type.
        let control = unsafe { std::mem::transmute::<*const c_void, Control>(found) };
        Some([SET_PROTOCOL, SET_IDLE].map(|(request, value)| {
            let nothing = std::ptr::null_mut();
            // SAFETY: the handle is open and nothing is sent along.
            unsafe {
                control(
                    handle,
                    TO_INTERFACE,
                    request,
                    value,
                    number.into(),
                    nothing,
                    0,
                    100,
                )
            }
        }))
    }
}

#[derive(Default)]
struct State {
    connected: bool,
    last: Option<Reading>,
    new: Vec<Option<Reading>>,
    motors: [u8; 2],
}

type Shared = Mutex<State>;

/// Every update of `State` is complete before anything can panic.
fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The Xbox controller on a cable, if there is one.
#[derive(Default)]
pub struct XboxPad(Option<Arc<Shared>>);

impl XboxPad {
    /// As [`super::Pads::read`]. The first call starts looking for a controller.
    pub fn read(&mut self) -> Vec<Option<Reading>> {
        let shared = self.0.get_or_insert_with(|| {
            let shared = Arc::<Shared>::default();
            let weak = Arc::downgrade(&shared);
            let started = std::thread::Builder::new()
                .name("usb-pad".into())
                .spawn(move || look(&weak));
            if let Err(error) = started {
                eprintln!("Xbox controller: {error}");
            }
            shared
        });
        let mut state = lock(shared);
        let new = std::mem::take(&mut state.new);
        if new.is_empty() {
            vec![state.last]
        } else {
            new
        }
    }

    /// The low and the high motor's strength, until the next call.
    pub fn vibrate(&self, motors: [u8; 2]) {
        if let Some(shared) = &self.0 {
            lock(shared).motors = motors;
        }
    }
}

fn look(shared: &Weak<Shared>) {
    let Some(usb) = Usb::load() else { return };
    // SAFETY: takes nothing.
    let started = unsafe { (usb.init)() };
    eprintln!("USB for an Xbox controller: {started:#x}");
    if started < 0 {
        return;
    }
    let mut seen = Seen::default();
    while shared.strong_count() > 0 {
        for (device, address, handle) in listed(usb, &mut seen, may_be_xbox) {
            let ended = Connection::new(usb, handle, device).and_then(|mut pad| pad.serve(shared));
            // SAFETY: the handle is open, and not used after this.
            unsafe { (usb.close)(handle) };
            if let Err(why) = ended {
                // What it is doesn't change while it is plugged in; a fault may pass.
                if why.starts_with(NO_CONTROLS) {
                    seen.others.insert((address, device));
                }
                seen.say(format!("USB {device}: {why}"));
            }
            if let Some(shared) = shared.upgrade() {
                let mut state = lock(&shared);
                if std::mem::take(&mut state.connected) {
                    state.last = None;
                    state.new.push(None);
                }
            }
        }
        std::thread::sleep(RETRY);
    }
}

const NO_CONTROLS: &str = "not an Xbox controller";

#[derive(Default)]
pub(crate) struct Seen {
    /// The devices plugged in that are something else.
    pub(crate) others: HashSet<(u8, Device)>,
    /// The same fault comes back every two seconds; said once.
    said: HashSet<String>,
}

impl Seen {
    pub(crate) fn say(&mut self, line: String) {
        if !self.said.contains(&line) {
            eprintln!("{line}");
            self.said.insert(line);
        }
    }
}

/// The devices plugged in that `may_be` what is looked for by their device descriptor, opened: any maker's, known
/// by its interfaces.
pub(crate) fn listed(
    usb: Usb,
    seen: &mut Seen,
    may_be: fn(&[u8; 18]) -> bool,
) -> Vec<(Device, u8, Handle)> {
    let mut list = std::ptr::null_mut();
    // SAFETY: the library is up and writes the one pointer.
    let count = unsafe { (usb.list)(&mut list) };
    if count < 0 || list.is_null() {
        seen.say(format!("USB devices: {count:#x}"));
        return Vec::new();
    }
    let mut there = HashSet::new();
    let mut opened = Vec::new();
    for place in 0..count as usize {
        let mut descriptor = [0; 18];
        // SAFETY: the list has `count` devices until it is freed, and a device descriptor is 18 bytes.
        let (listed, address, result) = unsafe {
            let listed = *list.add(place);
            let result = (usb.identify)(listed, descriptor.as_mut_ptr());
            (listed, (usb.address)(listed), result)
        };
        let device = Device::of(&descriptor);
        if result < 0 {
            seen.say(format!("USB device {address}: no descriptor ({result:#x})"));
            continue;
        }
        there.insert((address, device));
        if !may_be(&descriptor) || seen.others.contains(&(address, device)) {
            continue;
        }
        let mut handle = std::ptr::null_mut();
        // SAFETY: the device is on the list; its handle keeps it after the list is freed.
        let result = unsafe { (usb.open)(listed, &mut handle) };
        if result < 0 || handle.is_null() {
            seen.say(format!(
                "USB {device}: the console doesn't open it ({result:#x})"
            ));
        } else {
            opened.push((device, address, handle));
        }
    }
    // SAFETY: the list is this call's, and not used after this.
    unsafe { (usb.free_list)(list, 1) };
    seen.others.retain(|other| there.contains(other));
    opened
}

struct Connection {
    usb: Usb,
    handle: Handle,
    controls: Interface,
    count: u8,
}

impl Connection {
    fn new(usb: Usb, handle: Handle, device: Device) -> Result<Self, String> {
        let descriptor = usb.configuration(handle)?;
        let controls = interface(&descriptor)
            .ok_or_else(|| format!("{NO_CONTROLS}, interfaces {:02x?}", interfaces(&descriptor)))?;
        usb.take(handle, controls.number)?;
        let mut pad = Self {
            usb,
            handle,
            controls,
            count: 0,
        };
        for message in controls.protocol.start(device) {
            pad.send(message)?;
        }
        eprintln!("Xbox controller {device}: started, {controls:?}");
        Ok(pad)
    }

    fn send(&mut self, message: &[u8]) -> Result<(), String> {
        let mut message = message.to_vec();
        if self.controls.protocol.counts() {
            self.count = self.count.checked_add(1).unwrap_or(1);
            message[2] = self.count;
        }
        self.send_as_is(&mut message)
    }

    fn send_as_is(&mut self, message: &mut [u8]) -> Result<(), String> {
        let mut sent = 0;
        // SAFETY: the handle is open and the buffer as long as said.
        let result = unsafe {
            (self.usb.transfer)(
                self.handle,
                self.controls.output,
                message.as_mut_ptr(),
                message.len() as c_int,
                &mut sent,
                100,
            )
        };
        if result == 0 || timed_out(result) {
            Ok(())
        } else {
            Err(format!("write {result:#x}"))
        }
    }

    /// Reads until the controller or the game is gone.
    fn serve(&mut self, shared: &Weak<Shared>) -> Result<(), String> {
        let mut motors = [0; 2];
        loop {
            let mut report = [0; 64];
            let mut length = 0;
            // SAFETY: as in `send_as_is`.
            let result = unsafe {
                (self.usb.transfer)(
                    self.handle,
                    self.controls.input,
                    report.as_mut_ptr(),
                    64,
                    &mut length,
                    WAIT,
                )
            };
            if result != 0 && !timed_out(result) {
                return Err(format!("read {result:#x}"));
            }
            let length = usize::try_from(length).unwrap_or(0).min(64);
            let said = self.controls.protocol.read(&report[..length]);
            let Some(shared) = shared.upgrade() else {
                return Ok(());
            };
            let wanted = {
                let mut state = lock(&shared);
                if let Said::Controls(reading) = said {
                    state.connected = true;
                    state.last = Some(reading);
                    if state.new.len() == KEPT {
                        state.new.remove(0);
                    }
                    state.new.push(Some(reading));
                }
                state.motors
            };
            if let Said::Answer(mut answer) = said {
                self.send_as_is(&mut answer)?;
            }
            if wanted != motors {
                motors = wanted;
                self.send(&self.controls.protocol.vibrate(motors))?;
            }
        }
    }
}

/// libusb's code for it, or the console's own form of that.
pub(crate) fn timed_out(result: c_int) -> bool {
    result == -7 || result.cast_unsigned() == 0x8024_0007
}
