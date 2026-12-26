use std::cell::Cell;
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::input::{self, Input};
use super::keymap::{self, Held, Layout};
use super::{
    DeviceId, MonitorHandle, PlatformSpecificEventLoopAttributes, WindowId, DISPLAY,
};
use crate::cursor::{CustomCursor as RootCustomCursor, CustomCursorSource};
use crate::error::EventLoopError;
use crate::dpi::PhysicalPosition;
use crate::event::{
    self, DeviceEvent, ElementState, Event, MouseButton, MouseScrollDelta, StartCause, WindowEvent,
};
use crate::event_loop::{self, ControlFlow, DeviceEvents};
use crate::window::{Theme, WindowId as RootWindowId};

/// What windows and proxies on any thread leave for the loop.
#[derive(Default)]
struct Pending {
    last_window: u64,
    created: VecDeque<WindowId>,
    destroyed: VecDeque<WindowId>,
    redraws: VecDeque<WindowId>,
    /// A proxy sent a user event.
    user_event: bool,
    /// What the keyboard and mouse did, oldest first.
    inputs: Vec<Input>,
}

impl Pending {
    fn is_empty(&self) -> bool {
        self.created.is_empty()
            && self.destroyed.is_empty()
            && self.redraws.is_empty()
            && !self.user_event
            && self.inputs.is_empty()
    }
}

/// The console draws no pointer and keeps none inside anything: this is where the mouse has it.
#[derive(Clone, Copy)]
pub(super) struct Pointer {
    pub(super) position: PhysicalPosition<f64>,
    /// A mouse moved it since one was connected.
    pub(super) used: bool,
    pub(super) visible: bool,
    pub(super) locked: bool,
}

impl Default for Pointer {
    fn default() -> Self {
        let position =
            PhysicalPosition::new(f64::from(DISPLAY.width) / 2.0, f64::from(DISPLAY.height) / 2.0);
        Self { position, used: false, visible: true, locked: false }
    }
}

impl Pointer {
    pub(super) fn place(&mut self, x: f64, y: f64) {
        self.position.x = x.clamp(0.0, f64::from(DISPLAY.width - 1));
        self.position.y = y.clamp(0.0, f64::from(DISPLAY.height - 1));
    }
}

/// Mice count for a desktop; the pointer crosses this display at the speed it would have at 1920x1080.
const POINTER_SPEED: f64 = 2.0;

#[derive(Default)]
pub(super) struct Shared {
    pending: Mutex<Pending>,
    wake: Condvar,
    pointer: Mutex<Pointer>,
}

impl Shared {
    /// Every update of `Pending` is complete before anything can panic, so a poisoned lock
    /// still guards a whole value.
    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update<R>(&self, f: impl FnOnce(&mut Pending) -> R) -> R {
        let result = f(&mut self.lock());
        self.wake.notify_one();
        result
    }

    pub(super) fn pointer<R>(&self, f: impl FnOnce(&mut Pointer) -> R) -> R {
        f(&mut self.pointer.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn input(&self, inputs: Vec<Input>) {
        self.update(|pending| {
            for input in inputs {
                // A slow frame gets one long movement, not many short ones.
                match (pending.inputs.last_mut(), input) {
                    (Some(Input::Motion { x, y }), Input::Motion { x: more_x, y: more_y }) => {
                        *x += more_x;
                        *y += more_y;
                    },
                    _ => pending.inputs.push(input),
                }
            }
        });
    }

    pub(super) fn create_window(&self) -> WindowId {
        self.update(|pending| {
            pending.last_window += 1;
            let id = WindowId(pending.last_window);
            pending.created.push_back(id);
            id
        })
    }

    pub(super) fn destroy_window(&self, id: WindowId) {
        self.update(|pending| {
            pending.redraws.retain(|redraw| *redraw != id);
            pending.destroyed.push_back(id);
        });
    }

    pub(super) fn request_redraw(&self, id: WindowId) {
        self.update(|pending| {
            if !pending.redraws.contains(&id) {
                pending.redraws.push_back(id);
            }
        });
    }

    /// Sleeps until something is pending or `until` passes. Returns whether `until` passed.
    fn wait(&self, until: Option<Instant>) -> bool {
        let mut pending = self.lock();
        while pending.is_empty() {
            pending = match until {
                None => self.wake.wait(pending).unwrap_or_else(PoisonError::into_inner),
                Some(until) => {
                    let Some(left) = until.checked_duration_since(Instant::now()) else {
                        return true;
                    };
                    self.wake
                        .wait_timeout(pending, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                },
            };
        }
        until.is_some_and(|until| until <= Instant::now())
    }
}

pub struct EventLoop<T: 'static> {
    window_target: event_loop::ActiveEventLoop,
    user_events_sender: mpsc::Sender<T>,
    user_events_receiver: mpsc::Receiver<T>,
}

impl<T: 'static> EventLoop<T> {
    pub(crate) fn new(_: &PlatformSpecificEventLoopAttributes) -> Result<Self, EventLoopError> {
        let (user_events_sender, user_events_receiver) = mpsc::channel();
        let shared = Arc::<Shared>::default();
        let weak = Arc::downgrade(&shared);
        if let Err(error) =
            std::thread::Builder::new().name("input".into()).spawn(move || input::run(weak))
        {
            eprintln!("No keyboard and mouse: {error}");
        }
        Ok(Self {
            window_target: event_loop::ActiveEventLoop {
                p: ActiveEventLoop {
                    control_flow: Cell::new(ControlFlow::default()),
                    exit: Cell::new(false),
                    shared,
                },
                _marker: PhantomData,
            },
            user_events_sender,
            user_events_receiver,
        })
    }

    pub fn run<F>(self, mut event_handler: F) -> Result<(), EventLoopError>
    where
        F: FnMut(Event<T>, &event_loop::ActiveEventLoop),
    {
        let target = &self.window_target;
        let shared = &target.p.shared;
        let mut start_cause = StartCause::Init;
        let mut keys = Keys { layout: input::layout(), held: Held::default() };
        let mut front = None;

        loop {
            event_handler(Event::NewEvents(start_cause), target);
            if start_cause == StartCause::Init {
                event_handler(Event::Resumed, target);
            }

            // Each queue is taken before its events run: a handler can create, destroy or
            // redraw a window. What it adds waits for the next iteration.
            let (created, destroyed) = {
                let mut pending = shared.lock();
                (std::mem::take(&mut pending.created), std::mem::take(&mut pending.destroyed))
            };
            for id in created {
                let window_id = RootWindowId(id);
                // The title is in front from its start, and its size never changes.
                for event in [
                    WindowEvent::Resized(DISPLAY),
                    WindowEvent::Focused(true),
                    WindowEvent::CursorEntered { device_id: event::DeviceId(DeviceId) },
                ] {
                    event_handler(Event::WindowEvent { window_id, event }, target);
                }
                shared.request_redraw(id);
                front = Some(window_id);
            }
            for id in destroyed {
                front = front.filter(|front| *front != RootWindowId(id));
                event_handler(
                    Event::WindowEvent {
                        window_id: RootWindowId(id),
                        event: WindowEvent::Destroyed,
                    },
                    target,
                );
            }

            let inputs = std::mem::take(&mut shared.lock().inputs);
            if let Some(window_id) = front {
                for input in inputs {
                    keys.dispatch(input, shared, window_id, &mut |event| event_handler(event, target));
                }
            }

            shared.lock().user_event = false;
            while let Ok(event) = self.user_events_receiver.try_recv() {
                event_handler(Event::UserEvent(event), target);
            }

            let redraws = std::mem::take(&mut shared.lock().redraws);
            for id in redraws {
                event_handler(
                    Event::WindowEvent {
                        window_id: RootWindowId(id),
                        event: WindowEvent::RedrawRequested,
                    },
                    target,
                );
            }

            event_handler(Event::AboutToWait, target);
            if target.p.exiting() {
                break;
            }

            let start = Instant::now();
            start_cause = match target.p.control_flow() {
                ControlFlow::Poll => StartCause::Poll,
                ControlFlow::Wait => {
                    shared.wait(None);
                    StartCause::WaitCancelled { start, requested_resume: None }
                },
                ControlFlow::WaitUntil(requested_resume) => {
                    if shared.wait(Some(requested_resume)) {
                        StartCause::ResumeTimeReached { start, requested_resume }
                    } else {
                        StartCause::WaitCancelled {
                            start,
                            requested_resume: Some(requested_resume),
                        }
                    }
                },
            };
        }

        event_handler(Event::LoopExiting, target);
        // The game's launcher has a loop, then the game: nothing of this one outlives it.
        event_loop::EventLoopBuilder::<()>::allow_event_loop_recreation();
        Ok(())
    }

    pub fn window_target(&self) -> &event_loop::ActiveEventLoop {
        &self.window_target
    }

    pub fn create_proxy(&self) -> EventLoopProxy<T> {
        EventLoopProxy {
            user_events_sender: self.user_events_sender.clone(),
            shared: self.window_target.p.shared.clone(),
        }
    }
}

/// Turns what the devices did into the window's events.
struct Keys {
    layout: Layout,
    held: Held,
}

impl Keys {
    fn dispatch<T: 'static>(
        &mut self,
        input: Input,
        shared: &Shared,
        window_id: RootWindowId,
        send: &mut dyn FnMut(Event<T>),
    ) {
        let device_id = event::DeviceId(DeviceId);
        let state = |down| if down { ElementState::Pressed } else { ElementState::Released };
        let mut window = |event| send(Event::WindowEvent { window_id, event });
        match input {
            Input::Key { usage, down, repeat, held } => {
                let before = std::mem::replace(&mut self.held, held).modifiers(self.layout);
                let modifiers = held.modifiers(self.layout);
                let event = keymap::event(usage, down, repeat, &held, self.layout);
                window(WindowEvent::KeyboardInput { device_id, event, is_synthetic: false });
                if modifiers != before {
                    window(WindowEvent::ModifiersChanged(modifiers.into()));
                }
            },
            Input::Motion { x, y } => {
                let moved = shared.pointer(|pointer| {
                    pointer.used = true;
                    if pointer.locked {
                        return None;
                    }
                    let from = pointer.position;
                    pointer.place(from.x + x * POINTER_SPEED, from.y + y * POINTER_SPEED);
                    Some(pointer.position)
                });
                if let Some(position) = moved {
                    window(WindowEvent::CursorMoved { device_id, position });
                }
                send(Event::DeviceEvent {
                    device_id,
                    event: DeviceEvent::MouseMotion { delta: (x, y) },
                });
            },
            Input::Button { button, down } => {
                shared.pointer(|pointer| pointer.used = true);
                let button = match button {
                    0 => MouseButton::Left,
                    1 => MouseButton::Right,
                    2 => MouseButton::Middle,
                    3 => MouseButton::Back,
                    _ => MouseButton::Forward,
                };
                window(WindowEvent::MouseInput { device_id, state: state(down), button });
            },
            Input::Wheel { x, y } => window(WindowEvent::MouseWheel {
                device_id,
                delta: MouseScrollDelta::LineDelta(x, y),
                phase: event::TouchPhase::Moved,
            }),
            Input::MouseGone => shared.pointer(|pointer| pointer.used = false),
        }
    }
}

pub struct EventLoopProxy<T: 'static> {
    user_events_sender: mpsc::Sender<T>,
    shared: Arc<Shared>,
}

impl<T> EventLoopProxy<T> {
    pub fn send_event(&self, event: T) -> Result<(), event_loop::EventLoopClosed<T>> {
        self.user_events_sender
            .send(event)
            .map_err(|mpsc::SendError(event)| event_loop::EventLoopClosed(event))?;
        self.shared.update(|pending| pending.user_event = true);
        Ok(())
    }
}

impl<T> Clone for EventLoopProxy<T> {
    fn clone(&self) -> Self {
        Self {
            user_events_sender: self.user_events_sender.clone(),
            shared: self.shared.clone(),
        }
    }
}

impl<T> Unpin for EventLoopProxy<T> {}

pub struct ActiveEventLoop {
    control_flow: Cell<ControlFlow>,
    exit: Cell<bool>,
    pub(super) shared: Arc<Shared>,
}

impl ActiveEventLoop {
    pub fn create_custom_cursor(&self, source: CustomCursorSource) -> RootCustomCursor {
        let _ = source.inner;
        RootCustomCursor { inner: super::PlatformCustomCursor }
    }

    pub fn primary_monitor(&self) -> Option<MonitorHandle> {
        Some(MonitorHandle)
    }

    pub fn available_monitors(&self) -> VecDeque<MonitorHandle> {
        VecDeque::from([MonitorHandle])
    }

    pub fn listen_device_events(&self, _allowed: DeviceEvents) {}

    pub fn system_theme(&self) -> Option<Theme> {
        None
    }

    #[cfg(feature = "rwh_06")]
    pub fn raw_display_handle_rwh_06(
        &self,
    ) -> Result<rwh_06::RawDisplayHandle, rwh_06::HandleError> {
        Ok(display_handle())
    }

    pub fn set_control_flow(&self, control_flow: ControlFlow) {
        self.control_flow.set(control_flow)
    }

    pub fn control_flow(&self) -> ControlFlow {
        self.control_flow.get()
    }

    pub(crate) fn exit(&self) {
        self.exit.set(true);
    }

    pub(crate) fn exiting(&self) -> bool {
        self.exit.get()
    }

    pub(crate) fn owned_display_handle(&self) -> OwnedDisplayHandle {
        OwnedDisplayHandle
    }
}

/// The display as raw-window-handle can name it: a bare display plane, as on DRM. The console
/// has no DRM device, so there is no descriptor; wgpu-hal's `vulkan/ps5.rs` reads none.
#[cfg(feature = "rwh_06")]
pub(super) fn display_handle() -> rwh_06::RawDisplayHandle {
    rwh_06::DrmDisplayHandle::new(-1).into()
}

#[derive(Clone)]
pub(crate) struct OwnedDisplayHandle;

impl OwnedDisplayHandle {
    #[cfg(feature = "rwh_06")]
    pub fn raw_display_handle_rwh_06(
        &self,
    ) -> Result<rwh_06::RawDisplayHandle, rwh_06::HandleError> {
        Ok(display_handle())
    }
}
