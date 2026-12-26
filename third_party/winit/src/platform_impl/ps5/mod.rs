//! PlayStation 5: one fullscreen window on the console's display.
//!
//! The console has no window system. A title owns the whole display and presents through Vulkan's
//! `VK_KHR_display` (wgpu-hal, `vulkan/ps5.rs`), so a window here is only its size, its identity
//! and the events the loop owes it. Controllers don't come through winit; keyboards and mice do.
#![cfg(ps5_platform)]

use std::fmt;

use smol_str::SmolStr;

use crate::dpi::{PhysicalPosition, PhysicalSize};
use crate::keyboard::{Key, NativeKeyCode, PhysicalKey};

pub(crate) use self::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy, OwnedDisplayHandle};
mod event_loop;

mod input;
mod keymap;

pub use self::window::Window;
mod window;

pub(crate) use crate::cursor::{
    NoCustomCursor as PlatformCustomCursor, NoCustomCursor as PlatformCustomCursorSource,
};
pub(crate) use crate::icon::NoIcon as PlatformIcon;

/// The display's mode. VideoOut always takes this one and scales it to the television; it is
/// the largest mode the Vulkan driver lists, which is the one wgpu-hal presents in.
const DISPLAY: PhysicalSize<u32> = PhysicalSize::new(3840, 2160);
/// What the display refreshes at, told by whoever chose its mode (wgpu-hal's `vulkan/ps5.rs`).
#[no_mangle]
static PS5_DISPLAY_MILLIHERTZ: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(59_940);

fn refresh_rate() -> u32 {
    PS5_DISPLAY_MILLIHERTZ.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PlatformSpecificEventLoopAttributes {}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlatformSpecificWindowAttributes;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WindowId(u64);

impl WindowId {
    pub const fn dummy() -> Self {
        WindowId(u64::MAX)
    }
}

impl From<WindowId> for u64 {
    fn from(id: WindowId) -> Self {
        id.0
    }
}

impl From<u64> for WindowId {
    fn from(id: u64) -> Self {
        Self(id)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct DeviceId;

impl DeviceId {
    pub const fn dummy() -> Self {
        DeviceId
    }
}

/// Nothing in this backend asks the system for something it can refuse.
#[derive(Clone, Debug)]
pub enum OsError {}

impl fmt::Display for OsError {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct MonitorHandle;

impl MonitorHandle {
    pub fn name(&self) -> Option<String> {
        Some("PlayStation 5".to_owned())
    }

    pub fn size(&self) -> PhysicalSize<u32> {
        DISPLAY
    }

    pub fn position(&self) -> PhysicalPosition<i32> {
        (0, 0).into()
    }

    pub fn scale_factor(&self) -> f64 {
        1.0
    }

    pub fn refresh_rate_millihertz(&self) -> Option<u32> {
        Some(refresh_rate())
    }

    pub fn video_modes(&self) -> impl Iterator<Item = VideoModeHandle> {
        std::iter::once(VideoModeHandle)
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct VideoModeHandle;

impl VideoModeHandle {
    pub fn size(&self) -> PhysicalSize<u32> {
        DISPLAY
    }

    pub fn bit_depth(&self) -> u16 {
        32
    }

    pub fn refresh_rate_millihertz(&self) -> u32 {
        refresh_rate()
    }

    pub fn monitor(&self) -> MonitorHandle {
        MonitorHandle
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct KeyEventExtra {
    pub key_without_modifiers: Key,
    pub text_with_all_modifiers: Option<SmolStr>,
}

/// The console names keys by HID usage and winit has no scancode for that.
pub(crate) fn physicalkey_to_scancode(_key: PhysicalKey) -> Option<u32> {
    None
}

pub(crate) fn scancode_to_physicalkey(_scancode: u32) -> PhysicalKey {
    PhysicalKey::Unidentified(NativeKeyCode::Unidentified)
}
