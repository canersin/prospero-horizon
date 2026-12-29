//! The DualSenses of a PlayStation 5 title (docs/ps5.md), one for each signed-in user, read and driven
//! through the console's own pad library, and an Xbox controller on a USB cable: what `hardware.rs` does
//! elsewhere through gilrs and HID. Alone, a player plays with whichever was touched last. No adaptive
//! triggers yet.
use super::{super::Game, Connection, PadEvent, Pads};
use horizon_client::controller_ui::Device;
use horizon_client::gamepad::{self, Button, GlyphStyle, PadState, Pulse, Rumble};
use horizon_client_input::radial::stick_length;
use horizon_ps5_pad::{Reading, USERS, XboxPad, button};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// A user's place, or `XBOX`.
pub(in crate::game) type PadId = usize;
const XBOX: PadId = USERS;
const PADS: usize = USERS + 1;

/// The console's bits as the game's buttons. The console keeps Create for itself, so the touch pad's
/// click stands in for Select; an Xbox controller's View is read as that too.
const BUTTONS: [(u32, Button); 14] = [
    (button::CROSS, Button::South),
    (button::CIRCLE, Button::East),
    (button::SQUARE, Button::West),
    (button::TRIANGLE, Button::North),
    (button::L1, Button::LeftBumper),
    (button::R1, Button::RightBumper),
    (button::TOUCH_PAD, Button::Select),
    (button::OPTIONS, Button::Start),
    (button::L3, Button::LeftStick),
    (button::R3, Button::RightStick),
    (button::UP, Button::DPadUp),
    (button::DOWN, Button::DPadDown),
    (button::LEFT, Button::DPadLeft),
    (button::RIGHT, Button::DPadRight),
];

/// Every pad, read once a frame: by P1's game, or by `PadRouter` while splitscreen watches them.
#[derive(Default)]
struct Reader {
    dualsenses: horizon_ps5_pad::Pads,
    xbox: XboxPad,
    /// Each as last read; `None` while it is away.
    now: [Option<Reading>; PADS],
    /// The motors and the light each was last told.
    motors: [[u8; 2]; PADS],
    lights: [Option<[u8; 3]>; PADS],
}

impl Reader {
    /// What each did since the last read, oldest first (`horizon_ps5_pad::Pads::read`).
    fn read(&mut self) -> [Vec<Option<Reading>>; PADS] {
        let read = std::array::from_fn(|id| match id {
            XBOX => self.xbox.read(),
            user => self.dualsenses.read(user),
        });
        for (id, readings) in read.iter().enumerate() {
            let now = readings.last().copied().flatten();
            if now.is_some() && (self.now[id].is_none() || readings.contains(&None)) {
                // It may have forgotten what it was told.
                (self.motors[id], self.lights[id]) = Default::default();
            }
            self.now[id] = now;
        }
        if let Some(error) = self.dualsenses.take_error() {
            log::warn!("Controller: the console opened none: {error}");
        }
        read
    }

    fn vibrate(&mut self, id: PadId, motors: [u8; 2]) {
        if std::mem::replace(&mut self.motors[id], motors) == motors {
            return;
        }
        match id {
            XBOX => self.xbox.vibrate(motors),
            user => self.dualsenses.vibrate(user, motors),
        }
    }

    fn light(&mut self, id: PadId, colour: Option<[u8; 3]>) {
        if id != XBOX && std::mem::replace(&mut self.lights[id], colour) != colour {
            self.dualsenses.light(id, colour);
        }
    }

    fn still(&mut self) {
        (0..PADS).for_each(|id| self.vibrate(id, [0; 2]));
    }
}

#[derive(Default)]
pub(super) struct Devices {
    /// While `PadRouter` has the pads this one opened none, and does nothing.
    reader: Reader,
    /// The pad that plays.
    active: Option<PadId>,
    /// The vibration still to play: each step's motors and its end.
    rumble: VecDeque<([u8; 2], Instant)>,
    light: Option<[u8; 3]>,
    /// The pad `PadRouter` last played this player's vibration on.
    routed: Option<PadId>,
}

impl Devices {
    /// The motors' strength at the step due now.
    fn motors(&mut self) -> [u8; 2] {
        let now = Instant::now();
        while self.rumble.front().is_some_and(|(_, end)| *end <= now) {
            self.rumble.pop_front();
        }
        self.rumble.front().map_or([0; 2], |(motors, _)| *motors)
    }

    fn stop(&mut self) {
        self.rumble.clear();
        self.reader.still();
    }
}

/// What the game is told a pad is.
fn device_of(id: PadId) -> (Device, GlyphStyle) {
    let (name, (vendor, product), style) = if id == XBOX {
        let ids = horizon_ps5_pad::XBOX_SERIES;
        ("Xbox Wireless Controller", ids, GlyphStyle::Xbox)
    } else {
        let ids = (0x054c, 0x0ce6);
        (
            "DualSense Wireless Controller",
            ids,
            GlyphStyle::PlayStation,
        )
    };
    let device = Device {
        name: name.to_owned(),
        vendor: Some(vendor),
        product: Some(product),
    };
    (device, style)
}

fn keep_peaks(peaks: &mut [[f32; 2]; 2], state: &PadState) {
    for (peak, stick) in peaks.iter_mut().zip([state.left, state.right]) {
        if stick_length(stick) > stick_length(*peak) {
            *peak = stick;
        }
    }
}

fn state_of(reading: &Reading) -> PadState {
    let mut state = PadState {
        left: reading.left,
        right: reading.right,
        triggers: reading.triggers,
        ..PadState::default()
    };
    for (bit, button) in BUTTONS {
        state.set(button, reading.buttons & bit != 0);
    }
    state
}

impl Pads {
    pub(super) fn read(&mut self) -> PadState {
        self.peaks = [[0.0; 2]; 2];
        self.seen = gamepad::Seen::default();
        let mut state = PadState::default();
        let mut read = self.devices.reader.read();
        let there = |id: PadId| matches!(read[id].last(), Some(Some(_)));
        let touched = |id: PadId| read[id].iter().flatten().any(Reading::touched);
        let playing = self.devices.active.filter(|id| there(*id));
        let other = (0..PADS).find(|id| {
            there(*id) && touched(*id) && playing.is_none_or(|playing| !touched(playing))
        });
        let active = other
            .or(playing)
            .or_else(|| (0..PADS).find(|id| there(*id)));
        if active != self.devices.active {
            self.connection(active);
        }
        for reading in active.map_or_else(Vec::new, |id| std::mem::take(&mut read[id])) {
            state = reading.as_ref().map(state_of).unwrap_or_default();
            if reading.is_some() {
                self.seen.see(&state);
                keep_peaks(&mut self.peaks, &state);
            }
        }
        state
    }

    /// Play `steps` one after the other, at the player's strengths.
    pub(super) fn buzz(&mut self, steps: &[Pulse], vibration: f32, impulse: f32) {
        let level = |strength: f32| (strength.clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut end = Instant::now();
        let steps = steps.iter().map(|step| {
            let step = step.scaled(vibration, impulse);
            end += Duration::from_millis(u64::from(step.millis));
            ([level(step.strong), level(step.weak)], end)
        });
        self.devices.rumble = steps.collect();
    }

    pub(super) fn buzz_on(&mut self) {
        let motors = self.devices.motors();
        if let Some(id) = self.devices.active {
            self.devices.reader.vibrate(id, motors);
        }
    }

    /// `active` plays from now on.
    fn connection(&mut self, active: Option<PadId>) {
        self.devices.stop();
        let before = std::mem::replace(&mut self.devices.active, active);
        self.seen = gamepad::Seen::broken();
        if let Some(before) = before {
            self.played.gone(before);
        }
        if let Some(id) = active {
            let (device, style) = device_of(id);
            log::info!("Controller connected: {}", device.name);
            self.device = Some(device);
            self.style = style;
            self.connections.push(Connection::Connected(self.style));
        } else {
            log::info!("Controller disconnected");
            self.device = None;
            self.connections
                .push(Connection::Disconnected { active: true });
            self.menu.drop_held();
            self.menu.armed = None;
            self.menu.stop_craft();
            self.radial.cancel();
        }
    }

    pub(in crate::game) fn release_hardware(&mut self) {
        self.devices.stop();
    }

    pub(super) fn active(&self) -> Option<PadId> {
        self.devices.active
    }
}

/// Splitscreen: every pad, for every player's game in this process. The split decides which player each
/// drives.
#[derive(Default)]
pub(in crate::game) struct PadRouter {
    reader: Reader,
    started: bool,
    /// Since the last `events`, for each pad (`Pads::peaks`, `Pads::seen`).
    peaks: [[[f32; 2]; 2]; PADS],
    seen: [gamepad::Seen; PADS],
}

impl PadRouter {
    /// Take over the reader P1 has open. The pad P1 plays with (`Played`) stays P1's.
    pub(in crate::game) fn adopt(&mut self, pads: &mut Pads) -> Option<PadId> {
        if self.started {
            return None;
        }
        self.started = true;
        self.reader = std::mem::take(&mut pads.devices.reader);
        let playing = pads.played.pad();
        playing.filter(|id| self.reader.now[*id].is_some())
    }

    /// Routing ends: P1 gets the reader back and plays on with `owner`.
    pub(in crate::game) fn hand_back(&mut self, pads: &mut Pads, owner: Option<PadId>) {
        self.started = false;
        self.reader.still();
        pads.devices.reader = std::mem::take(&mut self.reader);
        pads.devices.active = owner;
    }

    /// P1 alone drives its pad's motors and light itself, for its turn.
    pub(in crate::game) fn lend_output(&mut self, pads: &mut Pads, id: PadId) {
        pads.devices.reader = std::mem::take(&mut self.reader);
        if pads.devices.active.replace(id) != Some(id) {
            pads.devices.stop();
        }
    }

    pub(in crate::game) fn reclaim_output(&mut self, pads: &mut Pads) {
        self.reader = std::mem::take(&mut pads.devices.reader);
    }

    /// The buttons pressed and the controllers gone or back since the last call, in order.
    pub(in crate::game) fn events(&mut self) -> Vec<PadEvent> {
        let mut before = self
            .reader
            .now
            .map(|reading| reading.as_ref().map(state_of));
        self.peaks = Default::default();
        self.seen = Default::default();
        let mut events = Vec::new();
        for (id, readings) in self.reader.read().into_iter().enumerate() {
            for reading in readings {
                let state = reading.as_ref().map(state_of);
                let was = std::mem::replace(&mut before[id], state);
                let Some(state) = state else {
                    if was.is_some() {
                        log::info!("Controller disconnected: {} ({id})", self.name(id));
                        self.seen[id] = gamepad::Seen::broken();
                        events.push(PadEvent::Gone(id));
                    }
                    continue;
                };
                if was.is_none() {
                    log::info!("Controller connected: {} ({id})", self.name(id));
                    events.push(PadEvent::Back(id));
                }
                self.seen[id].see(&state);
                keep_peaks(&mut self.peaks[id], &state);
                let pressed = Button::ALL.into_iter().filter(|button| {
                    state.held(*button) && !was.is_some_and(|was| was.held(*button))
                });
                events.extend(pressed.map(|button| PadEvent::Press(id, button)));
            }
        }
        events
    }

    /// Play on pad `id` what its player's turn asked for. An Xbox controller has no impulse triggers here.
    pub(in crate::game) fn play_rumbles(&mut self, pads: &mut Pads, id: Option<PadId>, _: bool) {
        let last = std::mem::replace(&mut pads.devices.routed, id);
        if let Some(last) = last.filter(|_| last != id) {
            self.reader.vibrate(last, [0; 2]);
        }
        let motors = pads.devices.motors();
        if let Some(id) = id {
            self.reader.vibrate(id, motors);
        }
    }

    pub(in crate::game) fn play_light(&mut self, pads: &mut Pads, id: Option<PadId>) {
        if let Some(id) = id {
            self.reader.light(id, pads.devices.light);
        }
    }

    /// `pad status` names the pad each player has (`Pads::device`).
    pub(in crate::game) fn report_status(&self, _: &mut Pads, _: Option<PadId>) {}

    pub(in crate::game) fn close_output(&mut self) {
        self.reader.still();
    }

    /// A user keeps its place, so the id alone knows a pad back (`owners::Identity::Id`).
    pub(in crate::game) fn uuid(&self, id: PadId) -> [u8; 16] {
        [id as u8 + 1; 16]
    }

    pub(in crate::game) fn state(&self, id: PadId) -> PadState {
        self.reader.now[id]
            .as_ref()
            .map(state_of)
            .unwrap_or_default()
    }

    pub(in crate::game) fn peaks(&self, id: PadId) -> [[f32; 2]; 2] {
        self.peaks[id]
    }

    pub(in crate::game) fn seen(&self, id: PadId) -> gamepad::Seen {
        self.seen[id].clone()
    }

    pub(in crate::game) fn name(&self, id: PadId) -> String {
        device_of(id).0.name
    }

    pub(in crate::game) fn style(&self, id: PadId) -> GlyphStyle {
        device_of(id).1
    }

    pub(in crate::game) fn device(&self, id: PadId) -> Option<Device> {
        self.reader.now[id].map(|_| device_of(id).0)
    }
}

impl Game<'_> {
    /// Controllers are turned off.
    pub(super) fn pad_output_off(&mut self) {
        self.pad.devices.stop();
    }

    /// After each poll: the vibration goes on, and the light bar follows the player; menus keep the last
    /// colour.
    pub(super) fn pad_output_frame(&mut self) {
        if !self.settings.controller.vibration || !self.pad_has_window() {
            self.pad.devices.rumble.clear();
        }
        let lightbar = self.settings.controller.lightbar;
        let light = match self.player.as_mut().filter(|_| self.title.is_none()) {
            Some(player) => {
                let max = player.attribute("minecraft:max_health").unwrap_or(20.0) as f32;
                lightbar.colour(player.health.health() / max.max(1.0), self.dim.id())
            }
            None => self.pad.devices.light,
        }
        .filter(|_| lightbar != gamepad::Lightbar::Off);
        let devices = &mut self.pad.devices;
        devices.light = light;
        if let Some(id) = devices.active {
            let motors = devices.motors();
            devices.reader.vibrate(id, motors);
            devices.reader.light(id, light);
        }
    }

    pub(in crate::game) fn pad_close_output(&mut self) {
        self.pad.devices.stop();
    }

    pub(super) fn pad_vibrate(&mut self, rumble: Rumble, _: Pulse) {
        let settings = &self.settings.controller;
        let (vibration, impulse) = (settings.vibration_strength, settings.impulse_strength);
        self.pad.buzz(&rumble.shape(), vibration, impulse);
    }

    pub(super) fn pad_devices_status(&self) -> Value {
        let name = self.pad.device.as_ref().map(|device| &device.name);
        json!({ "backend": true, "controllers": name.into_iter().collect::<Vec<_>>() })
    }
}
